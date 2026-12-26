//! Bounded first-record TCP reassembly. Original packets/metadata are retained,
//! never oversized replacement packets. This is not a general TCP endpoint.
use crate::{
    packet::{self, FlowKey, MAX_TLS_RECORD},
    probe::{ProbeRules, Rule},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};
use taira_protocol::{FakeMode, Profile, SplitOrder};
use zeroize::{Zeroize, Zeroizing};
#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;

pub const MAX_FLOWS: usize = 64;
pub const MAX_SEGMENTS: usize = 32;
pub const MAX_FLOW_BYTES: usize = 64 * 1024;
pub const MAX_BUFFERED_BYTES: usize = 2 * 1024 * 1024;
pub const HOLD_TIMEOUT_MS: u64 = 120;
const RECENT_FAKES: usize = 256;
const FAKE_MEMORY_MS: u64 = 5000;
const FAKES_PER_SECOND: u32 = 1024;

#[derive(Default, Clone, Copy, Debug)]
pub struct Counters {
    pub split: u64,
    /// Splits made in a ClientHello's first segment before its record was complete.
    pub first_segment: u64,
    pub reassembled: u64,
    pub fake_sent: u64,
}
struct Held<M> {
    bytes: Zeroizing<Vec<u8>>,
    metadata: M,
    offset: usize,
}
struct Flow<M> {
    profile: Profile,
    sequence: u32,
    deadline: u64,
    bytes: usize,
    packets: Vec<Held<M>>,
}

pub struct Processor<M: Copy> {
    /// The engine's profile, for every connection without a probe rule.
    base: Profile,
    /// The profile of the packet or held flow being handled right now.
    profile: Profile,
    probes: Arc<ProbeRules>,
    flows: HashMap<FlowKey, Flow<M>>,
    buffered: usize,
    next_deadline: Option<u64>,
    expired: Vec<FlowKey>,
    scratch: Zeroizing<Vec<u8>>,
    first: Zeroizing<Vec<u8>>,
    second: Zeroizing<Vec<u8>>,
    fake: Zeroizing<Vec<u8>>,
    recent: VecDeque<(FlowKey, u32, u64)>,
    fake_window: u64,
    fake_count: u32,
    counters: Counters,
}

impl<M: Copy> Processor<M> {
    pub fn new(profile: Profile) -> Result<Self, String> {
        profile.validate()?;
        let capacity = if profile.tcp_reassembly { MAX_FLOWS } else { 0 };
        let fake_capacity = if profile.fake_mode != FakeMode::Off {
            RECENT_FAKES
        } else {
            0
        };
        Ok(Self {
            base: profile,
            profile,
            probes: Arc::default(),
            flows: HashMap::with_capacity(capacity),
            buffered: 0,
            next_deadline: None,
            expired: Vec::with_capacity(capacity),
            scratch: Zeroizing::new(vec![0; MAX_TLS_RECORD]),
            first: Zeroizing::new(Vec::with_capacity(packet::MAX_PACKET_LEN)),
            second: Zeroizing::new(Vec::with_capacity(packet::MAX_PACKET_LEN)),
            fake: Zeroizing::new(Vec::with_capacity(256)),
            recent: VecDeque::with_capacity(fake_capacity),
            fake_window: 0,
            fake_count: 0,
            counters: Counters::default(),
        })
    }
    /// Looks up the service's test connections in `probes`.
    pub fn with_probes(mut self, probes: Arc<ProbeRules>) -> Self {
        self.probes = probes;
        self
    }
    pub fn counters(&self) -> Counters {
        self.counters
    }
    pub fn pending_flows(&self) -> usize {
        self.flows.len()
    }
    pub fn buffered_bytes(&self) -> usize {
        self.buffered
    }

    /// No periodic wakeup when no handshake is held. Deadline is never extended
    /// by retransmits or new fragments.
    pub fn wait_ms(&self, now: u64) -> Option<u32> {
        self.next_deadline
            .map(|deadline| deadline.saturating_sub(now).max(1).min(u32::MAX as u64 - 1) as u32)
    }
    fn update_deadline(&mut self) {
        self.next_deadline = self.flows.values().map(|f| f.deadline).min();
    }
    fn take(&mut self, key: &FlowKey) -> Option<Flow<M>> {
        let flow = self.flows.remove(key)?;
        self.buffered -= flow.bytes;
        self.update_deadline();
        Some(flow)
    }
    fn hold(&mut self, key: FlowKey, flow: Flow<M>) {
        self.buffered += flow.bytes;
        self.next_deadline = Some(
            self.next_deadline
                .map_or(flow.deadline, |t| t.min(flow.deadline)),
        );
        self.flows.insert(key, flow);
    }
    /// Releases a held flow without its complete record. The first segment (always
    /// at offset 0) takes the first-segment path; the other packets follow unchanged
    /// in arrival order, retransmitted copies included. Every packet is attempted,
    /// even after a failed send. `now` is None while flushing, so no fake is sent.
    fn release(
        &mut self,
        key: FlowKey,
        mut flow: Flow<M>,
        now: Option<u64>,
        send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
    ) -> bool {
        self.profile = flow.profile;
        let (head, rest) = flow
            .packets
            .split_first_mut()
            .expect("a held flow keeps its first segment");
        let released = self.emit_first_segment(
            &mut head.bytes,
            head.metadata,
            key,
            flow.sequence,
            now,
            send,
        );
        send_unchanged(rest, send) && released
    }
    pub fn expire(&mut self, now: u64, send: &mut impl FnMut(&mut [u8], M, bool) -> bool) -> bool {
        if self.next_deadline.is_none_or(|deadline| deadline > now) {
            return true;
        }
        self.expired.clear();
        self.expired.extend(
            self.flows
                .iter()
                .filter_map(|(key, flow)| (flow.deadline <= now).then_some(*key)),
        );
        let mut success = true;
        while let Some(key) = self.expired.pop() {
            if let Some(flow) = self.take(&key) {
                success &= self.release(key, flow, Some(now), send);
            }
        }
        success
    }
    /// Used on stop and errors, before the WinDivert send handle is closed.
    pub fn flush(&mut self, send: &mut impl FnMut(&mut [u8], M, bool) -> bool) -> bool {
        self.expired.clear();
        self.expired.extend(self.flows.keys().copied());
        let mut success = true;
        while let Some(key) = self.expired.pop() {
            if let Some(flow) = self.take(&key) {
                success &= self.release(key, flow, None, send);
            }
        }
        success
    }

    /// Callback true means successful injection. Third argument means checksum
    /// bytes are prepared (including intentional invalid checksums) and must not
    /// be recalculated; unmodified originals still require offload repair.
    pub fn process(
        &mut self,
        packet: &mut [u8],
        metadata: M,
        scope: u64,
        now: u64,
        send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
    ) -> bool {
        if !self.expire(now, send) {
            let _ = send(packet, metadata, false);
            return false;
        }
        let Some(view) = packet::tcp_view(packet, scope) else {
            return send(packet, metadata, false);
        };
        let (key, sequence, flags) = (view.key, view.sequence, view.flags);
        self.profile = match self.probes.get(key.is_ipv6(), key.source_port()) {
            None => self.base,
            Some(Rule::Use(profile)) => profile,
            Some(Rule::Untouched) => return send(packet, metadata, false),
        };
        if let Some(mut flow) = self.take(&key) {
            self.profile = flow.profile;
            if flags & (0x02 | 0x04 | 0x20) != 0 || flags & 0x10 == 0 {
                let result = self.release(key, flow, Some(now), send);
                return send(packet, metadata, false) && result;
            }
            if view.payload.is_empty() {
                if flags & 1 != 0 {
                    let result = self.release(key, flow, Some(now), send);
                    return send(packet, metadata, false) && result;
                }
                self.hold(key, flow);
                return send(packet, metadata, false);
            }
            let offset = sequence.wrapping_sub(flow.sequence) as usize;
            if !self.can_append(&flow, packet, offset, scope) {
                let result = self.release(key, flow, Some(now), send);
                return send(packet, metadata, false) && result;
            }
            flow.bytes += packet.len();
            flow.packets.push(Held {
                bytes: Zeroizing::new(packet.to_vec()),
                metadata,
                offset,
            });
            return self.continue_flow(key, flow, flags, scope, now, send);
        }
        if view.payload.is_empty() || flags & (0x02 | 0x04 | 0x20) != 0 || flags & 0x10 == 0 {
            return send(packet, metadata, false);
        }
        let target = match packet::record_target(view.payload) {
            Ok(target) => target,
            Err(()) => return send(packet, metadata, false),
        };
        if target.is_some_and(|end| end <= view.payload.len()) {
            let Some(point) = packet::split_point(view.payload, self.profile.split_at) else {
                return send(packet, metadata, false);
            };
            if !self.emit_fake(packet, metadata, key, sequence, now, send) {
                let _ = send(packet, metadata, false);
                return false;
            }
            return self.emit_real(packet, metadata, Some(point), send);
        }
        if !self.profile.tcp_reassembly
            || flags & 1 != 0
            || self.flows.len() >= MAX_FLOWS
            || packet.len() > MAX_FLOW_BYTES
            || self.buffered + packet.len() > MAX_BUFFERED_BYTES
        {
            return self.emit_first_segment(packet, metadata, key, sequence, Some(now), send);
        }
        let mut flow = Flow {
            profile: self.profile,
            sequence,
            deadline: now.saturating_add(HOLD_TIMEOUT_MS),
            bytes: packet.len(),
            packets: Vec::with_capacity(MAX_SEGMENTS),
        };
        flow.packets.push(Held {
            bytes: Zeroizing::new(packet.to_vec()),
            metadata,
            offset: 0,
        });
        self.hold(key, flow);
        true
    }

    fn can_append(&self, flow: &Flow<M>, bytes: &[u8], offset: usize, scope: u64) -> bool {
        let payload = packet::tcp_view(bytes, scope)
            .expect("validated TCP")
            .payload;
        if flow.packets.len() >= MAX_SEGMENTS
            || offset >= MAX_TLS_RECORD
            || offset + payload.len() > MAX_FLOW_BYTES
            || flow.bytes + bytes.len() > MAX_FLOW_BYTES
            || self.buffered + flow.bytes + bytes.len() > MAX_BUFFERED_BYTES
        {
            return false;
        }
        // Overlapping retransmits must agree byte for byte. Do not invent an
        // endpoint's first-wins/last-wins policy for conflicting overlap.
        for held in &flow.packets {
            let previous = packet::tcp_view(&held.bytes, scope)
                .expect("held TCP")
                .payload;
            let start = offset.max(held.offset);
            let end = (offset + payload.len()).min(held.offset + previous.len());
            if start < end
                && payload[start - offset..end - offset]
                    != previous[start - held.offset..end - held.offset]
            {
                return false;
            }
        }
        true
    }

    fn continue_flow(
        &mut self,
        key: FlowKey,
        mut flow: Flow<M>,
        flags: u8,
        scope: u64,
        now: u64,
        send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
    ) -> bool {
        let mut order = [0usize; MAX_SEGMENTS];
        for (i, slot) in order.iter_mut().enumerate().take(flow.packets.len()) {
            *slot = i;
        }
        let order = &mut order[..flow.packets.len()];
        order.sort_unstable_by_key(|i| flow.packets[*i].offset);
        let mut contiguous = 0;
        for &i in order.iter() {
            let held = &flow.packets[i];
            if held.offset > contiguous {
                break;
            }
            let payload = packet::tcp_view(&held.bytes, scope)
                .expect("held TCP")
                .payload;
            let end = (held.offset + payload.len()).min(MAX_TLS_RECORD);
            self.scratch[held.offset..end].copy_from_slice(&payload[..end - held.offset]);
            contiguous = contiguous.max(end);
        }
        let target = packet::record_target(&self.scratch[..contiguous]);
        let point = target
            .as_ref()
            .ok()
            .and_then(|t| *t)
            .filter(|end| *end <= contiguous)
            .map(|_| packet::split_point(&self.scratch[..contiguous], self.profile.split_at));
        self.scratch[..contiguous].zeroize();
        let target = match target {
            Err(()) => return self.release(key, flow, Some(now), send),
            Ok(target) => target,
        };
        if target.is_none_or(|end| end > contiguous) {
            if flags & 1 != 0 {
                return self.release(key, flow, Some(now), send);
            }
            self.hold(key, flow);
            return true;
        }
        // A complete record that is not a valid ClientHello passes unchanged.
        let Some(Some(point)) = point else {
            return send_unchanged(&mut flow.packets, send);
        };
        let mut success = self.emit_fake(
            &flow.packets[0].bytes,
            flow.packets[0].metadata,
            key,
            flow.sequence,
            now,
            send,
        );
        // Reverse profiles send later sequence ranges first, even if the input
        // arrived out of order. No combined oversized IP packet is generated.
        for index in 0..flow.packets.len() {
            let index = if self.profile.order == SplitOrder::Reverse {
                order[order.len() - 1 - index]
            } else {
                index
            };
            let held = &mut flow.packets[index];
            if success {
                let length = packet::tcp_view(&held.bytes, scope)
                    .expect("held TCP")
                    .payload
                    .len();
                let local = Some(point)
                    .filter(|p| *p > held.offset && *p < held.offset + length)
                    .map(|p| p - held.offset);
                success = self.emit_real(&mut held.bytes, held.metadata, local, send);
            } else {
                let _ = send(&mut held.bytes, held.metadata, false);
            }
        }
        if success {
            self.counters.reassembled += 1;
        }
        success
    }
    /// First-segment path: splits the first segment of a ClientHello whose record
    /// continues in later segments, without waiting for the rest. `now` is None
    /// while flushing, so no fake is sent.
    fn emit_first_segment(
        &mut self,
        bytes: &mut [u8],
        metadata: M,
        key: FlowKey,
        sequence: u32,
        now: Option<u64>,
        send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
    ) -> bool {
        let payload = packet::tcp_view(bytes, key.scope())
            .expect("validated TCP")
            .payload;
        let Some(point) = packet::first_segment_point(payload, self.profile.split_at) else {
            return send(bytes, metadata, false);
        };
        if let Some(now) = now {
            if !self.emit_fake(bytes, metadata, key, sequence, now, send) {
                let _ = send(bytes, metadata, false);
                return false;
            }
        }
        // emit_real counts a successful split; count it as a first-segment split too.
        let split = self.counters.split;
        let success = self.emit_real(bytes, metadata, Some(point), send);
        self.counters.first_segment += self.counters.split - split;
        success
    }
    fn emit_real(
        &mut self,
        bytes: &mut [u8],
        metadata: M,
        point: Option<usize>,
        send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
    ) -> bool {
        if point.is_some_and(|offset| {
            packet::split_payload_into(bytes, offset, &mut self.first, &mut self.second)
        }) {
            let (leading, trailing) = if self.profile.order == SplitOrder::Reverse {
                (&mut self.second, &mut self.first)
            } else {
                (&mut self.first, &mut self.second)
            };
            if send(leading, metadata, true) && send(trailing, metadata, true) {
                self.counters.split += 1;
                return true;
            }
            // TCP tolerates identical retransmitted bytes after a partial send.
            let _ = send(bytes, metadata, false);
            return false;
        }
        send(bytes, metadata, false)
    }
    fn emit_fake(
        &mut self,
        bytes: &[u8],
        metadata: M,
        key: FlowKey,
        sequence: u32,
        now: u64,
        send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
    ) -> bool {
        if self.profile.fake_mode == FakeMode::Off {
            return true;
        }
        while self
            .recent
            .front()
            .is_some_and(|(_, _, until)| *until <= now)
        {
            self.recent.pop_front();
        }
        if self
            .recent
            .iter()
            .any(|(k, seq, _)| *k == key && *seq == sequence)
        {
            return true;
        }
        if now.saturating_sub(self.fake_window) >= 1000 {
            self.fake_window = now;
            self.fake_count = 0;
        }
        let count = if self.profile.fake_mode == FakeMode::SequenceAndChecksum {
            2
        } else {
            1
        };
        if self.fake_count + count > FAKES_PER_SECOND {
            return true;
        }
        let ttl = (self.profile.fake_mode == FakeMode::Ttl).then_some(self.profile.fake_ttl);
        for index in 0..count {
            let checksum = self.profile.fake_mode == FakeMode::WrongChecksum
                || (self.profile.fake_mode == FakeMode::SequenceAndChecksum && index == 0);
            let built = if checksum {
                packet::checksum_fake_into(bytes, &mut self.fake)
            } else {
                packet::fake_into(bytes, ttl, &mut self.fake)
            };
            if !built {
                return true;
            }
            if !send(&mut self.fake, metadata, true) {
                return false;
            }
            self.counters.fake_sent += 1;
            self.fake_count += 1;
        }
        if self.recent.len() == RECENT_FAKES {
            self.recent.pop_front();
        }
        self.recent
            .push_back((key, sequence, now.saturating_add(FAKE_MEMORY_MS)));
        true
    }
}

/// Sends held packets unchanged in arrival order. Every packet is attempted, even
/// after a failed send.
fn send_unchanged<M: Copy>(
    packets: &mut [Held<M>],
    send: &mut impl FnMut(&mut [u8], M, bool) -> bool,
) -> bool {
    let mut success = true;
    for held in packets {
        success &= send(&mut held.bytes, held.metadata, false);
    }
    success
}
