//! A minimal NFQUEUE client on a raw `NETLINK_NETFILTER` socket. Only the messages the
//! engine needs are built: bind, copy mode, queue length, fail-open and verdicts. Received
//! messages are parsed with explicit bounds checks; nothing from them is logged.
use std::{
    io,
    ops::Range,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
};
use zeroize::Zeroizing;

const NETLINK_NETFILTER: i32 = 12;
const SOL_NETLINK: i32 = 270;
const NETLINK_NO_ENOBUFS: i32 = 5;

const NLMSG_HDRLEN: usize = 16;
const NFGENMSG_LEN: usize = 4;
const NLMSG_ERROR: u16 = 2;
const NLM_F_REQUEST: u16 = 1;
const NLM_F_ACK: u16 = 4;

const NFNL_SUBSYS_QUEUE: u16 = 3;
const NFQNL_MSG_PACKET: u16 = NFNL_SUBSYS_QUEUE << 8;
const NFQNL_MSG_VERDICT: u16 = (NFNL_SUBSYS_QUEUE << 8) | 1;
const NFQNL_MSG_CONFIG: u16 = (NFNL_SUBSYS_QUEUE << 8) | 2;

const NFQA_CFG_CMD: u16 = 1;
const NFQA_CFG_PARAMS: u16 = 2;
const NFQA_CFG_QUEUE_MAXLEN: u16 = 3;
const NFQA_CFG_MASK: u16 = 4;
const NFQA_CFG_FLAGS: u16 = 5;
const NFQNL_CFG_CMD_BIND: u8 = 1;
const NFQNL_COPY_PACKET: u8 = 2;
/// Packets the queue cannot hold are accepted unchanged instead of dropped.
const NFQA_CFG_F_FAIL_OPEN: u32 = 1;

const NFQA_PACKET_HDR: u16 = 1;
const NFQA_VERDICT_HDR: u16 = 2;
const NFQA_MARK: u16 = 3;
const NFQA_IFINDEX_OUTDEV: u16 = 6;
const NFQA_PAYLOAD: u16 = 10;
const NLA_TYPE_MASK: u16 = !(0x8000 | 0x4000);

/// Same bound as the WinDivert queue length on Windows.
pub const QUEUE_LENGTH: u32 = 2048;
/// Kernel socket buffer for queued packets (the WinDivert queue size on Windows).
const RECEIVE_BUFFER: i32 = 4 * 1024 * 1024;
/// One netlink message: headers, attributes and a packet of up to 64 KiB.
const MESSAGE_BUFFER: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Drop = 0,
    Accept = 1,
}

/// One queued packet. `payload` is the packet's range in the queue's message buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: u32,
    pub mark: u32,
    /// Output interface index; 0 when the kernel did not report one.
    pub output: u32,
    pub payload: Range<usize>,
}

/// A bound queue. Packets it holds stay in the kernel until they get a verdict; closing the
/// socket drops the ones still waiting, so owners pass them all before dropping the queue.
pub struct Queue {
    fd: OwnedFd,
    number: u16,
    sequence: u32,
    buffer: Zeroizing<Vec<u8>>,
    /// Received bytes and the start of the next message not yet returned.
    filled: usize,
    next: usize,
    request: Vec<u8>,
}

impl Queue {
    /// Opens a non-blocking netlink socket and binds queue `number`, copying whole packets.
    pub fn open(number: u16) -> Result<Self, String> {
        // SAFETY: plain socket creation; the result is checked and owned below.
        let fd = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                NETLINK_NETFILTER,
            )
        };
        if fd < 0 {
            return Err(format!(
                "Netfilter soketi açılamadı ({}). Hizmetin root olarak çalıştığını kontrol edin.",
                io::Error::last_os_error()
            ));
        }
        // SAFETY: `fd` is a new descriptor that nothing else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        // SAFETY: a zeroed sockaddr_nl with only the family set binds to a kernel-chosen port.
        let bound = unsafe {
            let mut address: libc::sockaddr_nl = std::mem::zeroed();
            address.nl_family = libc::AF_NETLINK as u16;
            libc::bind(
                fd.as_raw_fd(),
                (&address as *const libc::sockaddr_nl).cast(),
                std::mem::size_of::<libc::sockaddr_nl>() as u32,
            )
        };
        if bound != 0 {
            return Err("Netfilter soketi bağlanamadı.".into());
        }
        // Bigger buffers only reduce fail-open accepts under load; failure is not fatal.
        set_option(&fd, libc::SOL_SOCKET, libc::SO_RCVBUFFORCE, RECEIVE_BUFFER)
            .or_else(|_| set_option(&fd, libc::SOL_SOCKET, libc::SO_RCVBUF, RECEIVE_BUFFER))
            .ok();
        set_option(&fd, SOL_NETLINK, NETLINK_NO_ENOBUFS, 1).ok();
        let mut queue = Self {
            fd,
            number,
            sequence: 0,
            buffer: Zeroizing::new(vec![0; MESSAGE_BUFFER]),
            filled: 0,
            next: 0,
            request: Vec::with_capacity(64),
        };
        queue
            .configure(NFQA_CFG_CMD, &[NFQNL_CFG_CMD_BIND, 0, 0, 0])
            .map_err(|error| {
                if error.raw_os_error() == Some(libc::EBUSY) {
                    format!("NFQUEUE {number} başka bir program tarafından kullanılıyor.")
                } else {
                    format!("NFQUEUE {number} bağlanamadı ({error}).")
                }
            })?;
        let mut params = [0u8; 5];
        params[..4].copy_from_slice(&0xffffu32.to_be_bytes());
        params[4] = NFQNL_COPY_PACKET;
        queue
            .configure(NFQA_CFG_PARAMS, &params)
            .map_err(|_| "NFQUEUE kopyalama kipi ayarlanamadı.")?;
        queue
            .configure(NFQA_CFG_QUEUE_MAXLEN, &QUEUE_LENGTH.to_be_bytes())
            .map_err(|_| "NFQUEUE kuyruk sınırı ayarlanamadı.")?;
        // Mask and flags travel in one message; old kernels without flags still work.
        queue
            .configure_flags(NFQA_CFG_F_FAIL_OPEN)
            .map_err(|_| "NFQUEUE fail-open ayarlanamadı.")?;
        Ok(queue)
    }

    pub fn number(&self) -> u16 {
        self.number
    }

    /// Sends a config request and waits for its acknowledgement.
    fn configure(&mut self, kind: u16, value: &[u8]) -> io::Result<()> {
        self.begin(NFQNL_MSG_CONFIG, NLM_F_REQUEST | NLM_F_ACK);
        attribute(&mut self.request, kind, value);
        self.transact()
    }

    fn configure_flags(&mut self, flags: u32) -> io::Result<()> {
        self.begin(NFQNL_MSG_CONFIG, NLM_F_REQUEST | NLM_F_ACK);
        attribute(&mut self.request, NFQA_CFG_MASK, &flags.to_be_bytes());
        attribute(&mut self.request, NFQA_CFG_FLAGS, &flags.to_be_bytes());
        self.transact()
    }

    fn begin(&mut self, kind: u16, flags: u16) {
        self.sequence = self.sequence.wrapping_add(1);
        begin_message(&mut self.request, kind, flags, self.sequence, self.number);
    }

    fn transact(&mut self) -> io::Result<()> {
        finish_message(&mut self.request);
        self.send_request()?;
        let sequence = self.sequence;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() || !self.poll(remaining.as_millis() as i32)? {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let len = self.receive()?;
            for (kind, header_sequence, body) in messages(&self.buffer[..len]) {
                if kind == NLMSG_ERROR && header_sequence == sequence {
                    let code = body
                        .get(..4)
                        .map(|b| i32::from_ne_bytes(b.try_into().expect("four bytes")))
                        .ok_or(io::ErrorKind::InvalidData)?;
                    return if code == 0 {
                        Ok(())
                    } else {
                        Err(io::Error::from_raw_os_error(-code))
                    };
                }
            }
        }
    }

    fn send_request(&self) -> io::Result<()> {
        // SAFETY: the kernel address is a zeroed sockaddr_nl; the request buffer is live.
        let sent = unsafe {
            let mut address: libc::sockaddr_nl = std::mem::zeroed();
            address.nl_family = libc::AF_NETLINK as u16;
            libc::sendto(
                self.fd.as_raw_fd(),
                self.request.as_ptr().cast(),
                self.request.len(),
                0,
                (&address as *const libc::sockaddr_nl).cast(),
                std::mem::size_of::<libc::sockaddr_nl>() as u32,
            )
        };
        if sent < 0 {
            return Err(io::Error::last_os_error());
        }
        if sent as usize != self.request.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        Ok(())
    }

    /// Waits up to `timeout_ms` (negative: forever) for the socket to become readable.
    fn poll(&self, timeout_ms: i32) -> io::Result<bool> {
        let mut entry = libc::pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            // SAFETY: one live pollfd entry.
            let ready = unsafe { libc::poll(&mut entry, 1, timeout_ms) };
            if ready >= 0 {
                return Ok(ready > 0);
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    /// Reads one datagram into the buffer. A truncated datagram is an error.
    fn receive(&mut self) -> io::Result<usize> {
        loop {
            // SAFETY: the buffer is live and its length is passed.
            let len = unsafe {
                libc::recv(
                    self.fd.as_raw_fd(),
                    self.buffer.as_mut_ptr().cast(),
                    self.buffer.len(),
                    libc::MSG_TRUNC,
                )
            };
            if len < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            let len = len as usize;
            if len > self.buffer.len() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            return Ok(len);
        }
    }

    /// The next queued packet, or `None` when none is waiting (the socket is non-blocking).
    /// Acknowledgements and errors for verdicts are skipped. The payload stays valid in
    /// [`Queue::bytes`] until the next call.
    pub fn read(&mut self) -> io::Result<Option<Message>> {
        loop {
            while self.next < self.filled {
                let (message, consumed) = parse_one(&self.buffer[self.next..self.filled]);
                let start = self.next;
                self.next = consumed.map_or(self.filled, |consumed| self.next + consumed);
                if let Some(mut message) = message {
                    message.payload = start + message.payload.start..start + message.payload.end;
                    return Ok(Some(message));
                }
            }
            self.filled = 0;
            self.next = 0;
            match self.receive() {
                Ok(len) => self.filled = len,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                // A datagram that does not fit is unreadable; nothing else is lost.
                Err(error) if error.kind() == io::ErrorKind::InvalidData => continue,
                Err(error) => return Err(error),
            }
        }
    }

    /// The bytes of the last message returned by [`Queue::read`].
    pub fn bytes(&mut self, message: &Message) -> &mut [u8] {
        &mut self.buffer[message.payload.clone()]
    }

    /// True while a message already read from the socket is waiting to be returned.
    pub fn buffered(&self) -> bool {
        self.next < self.filled
    }

    /// Gives queued packet `id` its verdict. A verdict for an id the kernel no longer holds
    /// is reported back as an error message, which [`Queue::read`] skips.
    pub fn verdict(&mut self, id: u32, verdict: Verdict) -> bool {
        self.begin(NFQNL_MSG_VERDICT, NLM_F_REQUEST);
        let mut header = [0u8; 8];
        header[..4].copy_from_slice(&(verdict as u32).to_be_bytes());
        header[4..].copy_from_slice(&id.to_be_bytes());
        attribute(&mut self.request, NFQA_VERDICT_HDR, &header);
        finish_message(&mut self.request);
        self.send_request().is_ok()
    }
}

impl AsRawFd for Queue {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

fn set_option(fd: &OwnedFd, level: i32, name: i32, value: i32) -> io::Result<()> {
    // SAFETY: an i32 option value with its exact size.
    let result = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            level,
            name,
            (&value as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn begin_message(out: &mut Vec<u8>, kind: u16, flags: u16, sequence: u32, queue: u16) {
    out.clear();
    out.extend(0u32.to_ne_bytes()); // length, set by finish_message
    out.extend(kind.to_ne_bytes());
    out.extend(flags.to_ne_bytes());
    out.extend(sequence.to_ne_bytes());
    out.extend(0u32.to_ne_bytes()); // port id: the kernel fills it in
    out.push(libc::AF_UNSPEC as u8); // nfgen_family
    out.push(0); // NFNETLINK_V0
    out.extend(queue.to_be_bytes()); // res_id
}

fn attribute(out: &mut Vec<u8>, kind: u16, value: &[u8]) {
    out.extend(((4 + value.len()) as u16).to_ne_bytes());
    out.extend(kind.to_ne_bytes());
    out.extend(value);
    out.resize(align(out.len()), 0);
}

fn finish_message(out: &mut [u8]) {
    let len = out.len() as u32;
    out[..4].copy_from_slice(&len.to_ne_bytes());
}

const fn align(len: usize) -> usize {
    (len + 3) & !3
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}
fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
fn be32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

/// The netlink messages in a datagram: type, sequence and body (after the 16-byte header).
/// Iteration stops at the first malformed header.
fn messages(datagram: &[u8]) -> impl Iterator<Item = (u16, u32, &[u8])> {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let rest = datagram.get(offset..)?;
        let len = u32_at(rest, 0)? as usize;
        if len < NLMSG_HDRLEN || len > rest.len() {
            return None;
        }
        let kind = u16_at(rest, 4)?;
        let sequence = u32_at(rest, 8)?;
        offset += align(len).min(rest.len());
        Some((kind, sequence, &rest[NLMSG_HDRLEN..len]))
    })
}

/// Parses the first message in `bytes`. Returns the packet, if it is a well-formed packet
/// message, and how many bytes the message used (`None`: malformed, skip the rest).
fn parse_one(bytes: &[u8]) -> (Option<Message>, Option<usize>) {
    let Some(len) = u32_at(bytes, 0).map(|len| len as usize) else {
        return (None, None);
    };
    if len < NLMSG_HDRLEN || len > bytes.len() {
        return (None, None);
    }
    let consumed = Some(align(len).min(bytes.len()));
    if u16_at(bytes, 4) != Some(NFQNL_MSG_PACKET) || len < NLMSG_HDRLEN + NFGENMSG_LEN {
        return (None, consumed);
    }
    let mut offset = NLMSG_HDRLEN + NFGENMSG_LEN;
    let (mut id, mut mark, mut output, mut payload) = (None, 0, 0, None);
    while offset + 4 <= len {
        let Some(attribute_len) = u16_at(bytes, offset).map(usize::from) else {
            break;
        };
        if attribute_len < 4 || offset + attribute_len > len {
            return (None, consumed);
        }
        let kind = u16_at(bytes, offset + 2).unwrap_or(0) & NLA_TYPE_MASK;
        let value = offset + 4..offset + attribute_len;
        match kind {
            NFQA_PACKET_HDR if value.len() >= 7 => id = be32_at(bytes, value.start),
            NFQA_MARK if value.len() == 4 => mark = be32_at(bytes, value.start).unwrap_or(0),
            NFQA_IFINDEX_OUTDEV if value.len() == 4 => {
                output = be32_at(bytes, value.start).unwrap_or(0)
            }
            NFQA_PAYLOAD => payload = Some(value),
            _ => {}
        }
        offset += align(attribute_len);
    }
    match (id, payload) {
        (Some(id), Some(payload)) => (
            Some(Message {
                id,
                mark,
                output,
                payload,
            }),
            consumed,
        ),
        _ => (None, consumed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet_message(id: u32, mark: Option<u32>, output: Option<u32>, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        begin_message(&mut out, NFQNL_MSG_PACKET, 0, 0, 7);
        let mut header = id.to_be_bytes().to_vec();
        header.extend(0x0800u16.to_be_bytes());
        header.push(3);
        attribute(&mut out, NFQA_PACKET_HDR, &header);
        if let Some(mark) = mark {
            attribute(&mut out, NFQA_MARK, &mark.to_be_bytes());
        }
        if let Some(output) = output {
            attribute(&mut out, NFQA_IFINDEX_OUTDEV, &output.to_be_bytes());
        }
        attribute(&mut out, NFQA_PAYLOAD | 0x4000, payload);
        finish_message(&mut out);
        out
    }

    #[test]
    fn verdict_message_layout_matches_the_kernel_abi() {
        let mut out = Vec::new();
        begin_message(&mut out, NFQNL_MSG_VERDICT, NLM_F_REQUEST, 9, 0x1e15);
        attribute(&mut out, NFQA_VERDICT_HDR, &[0, 0, 0, 1, 0, 0, 0, 42]);
        finish_message(&mut out);
        assert_eq!(out.len(), 16 + 4 + 12);
        assert_eq!(u32_at(&out, 0), Some(32));
        assert_eq!(u16_at(&out, 4), Some(0x0301));
        assert_eq!(u16_at(&out, 6), Some(1));
        assert_eq!(u32_at(&out, 8), Some(9));
        assert_eq!(&out[16..20], &[0, 0, 0x1e, 0x15]);
        assert_eq!(u16_at(&out, 20), Some(12));
        assert_eq!(u16_at(&out, 22), Some(NFQA_VERDICT_HDR));
        assert_eq!(&out[24..32], &[0, 0, 0, 1, 0, 0, 0, 42]);
    }

    #[test]
    fn attributes_are_padded_to_four_bytes() {
        let mut out = Vec::new();
        attribute(&mut out, NFQA_CFG_PARAMS, &[1, 2, 3, 4, 5]);
        assert_eq!(out.len(), 12);
        assert_eq!(u16_at(&out, 0), Some(9));
        assert_eq!(&out[9..], &[0, 0, 0]);
    }

    #[test]
    fn packet_message_is_parsed_with_its_payload_range() {
        let bytes = packet_message(77, Some(0x10), Some(3), &[0x45, 1, 2]);
        let (message, consumed) = parse_one(&bytes);
        let message = message.unwrap();
        assert_eq!(consumed, Some(bytes.len()));
        assert_eq!((message.id, message.mark, message.output), (77, 0x10, 3));
        assert_eq!(&bytes[message.payload], &[0x45, 1, 2]);
        let (message, _) = parse_one(&packet_message(5, None, None, &[6]));
        let message = message.unwrap();
        assert_eq!((message.id, message.mark, message.output), (5, 0, 0));
    }

    #[test]
    fn malformed_and_foreign_messages_are_skipped_without_panicking() {
        let good = packet_message(1, None, None, &[0x60; 40]);
        // Every truncation is either skipped or rejected; never out of bounds.
        for len in 0..good.len() {
            let mut cut = good[..len].to_vec();
            if cut.len() >= 4 {
                let declared = cut.len() as u32;
                cut[..4].copy_from_slice(&declared.to_ne_bytes());
            }
            let (message, _) = parse_one(&cut);
            if let Some(message) = message {
                assert!(message.payload.end <= cut.len());
            }
        }
        // A length beyond the datagram stops parsing.
        let mut long = good.clone();
        long[..4].copy_from_slice(&((good.len() + 4) as u32).to_ne_bytes());
        assert_eq!(parse_one(&long), (None, None));
        // An attribute running past its message is rejected.
        let mut bad = good.clone();
        bad[20..22].copy_from_slice(&200u16.to_ne_bytes());
        assert_eq!(parse_one(&bad).0, None);
        // An error message (a stale verdict) is consumed and skipped.
        let mut error = Vec::new();
        begin_message(&mut error, NLMSG_ERROR, 0, 3, 0);
        error.extend((-libc::ENOENT).to_ne_bytes());
        finish_message(&mut error);
        assert_eq!(parse_one(&error), (None, Some(error.len())));
        // Two messages in one datagram both come out of the iterator.
        let both = [good.clone(), error.clone()].concat();
        let kinds: Vec<_> = messages(&both).map(|(kind, _, _)| kind).collect();
        assert_eq!(kinds, [NFQNL_MSG_PACKET, NLMSG_ERROR]);
    }
}
