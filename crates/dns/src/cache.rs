//! Bounded in-memory answer cache. Nothing is ever written to disk.
use crate::message::{age, answers, cache_ttl, set_id, Query, NEGATIVE_TTL};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const CAPACITY: usize = 1024;
/// Longest answer stored: the largest `udp_limit`. A longer one is never sent whole to a client.
const MAX_ANSWER: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub enum Hit {
    /// A ready-to-send answer carrying the asking query's ID and question bytes.
    Answer(Vec<u8>),
    /// A recent upstream failure: leave the original query alone.
    Pass,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    name: String,
    qtype: u16,
    qclass: u16,
    dnssec_ok: bool,
    checking_disabled: bool,
}

impl Key {
    fn of(query: &Query) -> Self {
        Self {
            name: query.name.clone(),
            qtype: query.qtype,
            qclass: query.qclass,
            dnssec_ok: query.dnssec_ok,
            checking_disabled: query.checking_disabled,
        }
    }
}

struct Entry {
    stored: Instant,
    expires: Instant,
    /// `None` marks a pass entry.
    answer: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct Cache {
    entries: HashMap<Key, Entry>,
}

impl Cache {
    pub fn get(&mut self, query: &Query, now: Instant) -> Option<Hit> {
        let key = Key::of(query);
        let entry = self.entries.get(&key)?;
        if now >= entry.expires {
            self.entries.remove(&key);
            return None;
        }
        let Some(stored) = &entry.answer else {
            return Some(Hit::Pass);
        };
        let elapsed = now.saturating_duration_since(entry.stored).as_secs();
        let mut bytes = stored.clone();
        let question = query.wire.get(query.question.clone())?;
        let target = bytes.get_mut(query.question.clone())?;
        target.copy_from_slice(question);
        set_id(&mut bytes, query.id);
        if !age(&mut bytes, u32::try_from(elapsed).unwrap_or(u32::MAX)) {
            self.entries.remove(&key);
            return None;
        }
        Some(Hit::Answer(bytes))
    }

    pub fn put_answer(&mut self, query: &Query, answer: &[u8], now: Instant) {
        if answer.len() > MAX_ANSWER || !answers(query, answer) {
            return;
        }
        let Some(ttl) = cache_ttl(answer).filter(|&ttl| ttl > 0) else {
            return;
        };
        self.insert(
            Key::of(query),
            Entry {
                stored: now,
                expires: now + Duration::from_secs(u64::from(ttl)),
                answer: Some(answer.to_vec()),
            },
            now,
        );
    }

    pub fn put_pass(&mut self, query: &Query, now: Instant) {
        self.insert(
            Key::of(query),
            Entry {
                stored: now,
                expires: now + Duration::from_secs(u64::from(NEGATIVE_TTL)),
                answer: None,
            },
            now,
        );
    }

    fn insert(&mut self, key: Key, entry: Entry, now: Instant) {
        if self.entries.len() >= CAPACITY && !self.entries.contains_key(&key) {
            self.entries.retain(|_, e| e.expires > now);
            if self.entries.len() >= CAPACITY {
                let earliest = self
                    .entries
                    .iter()
                    .min_by_key(|(_, e)| e.expires)
                    .map(|(k, _)| k.clone());
                if let Some(earliest) = earliest {
                    self.entries.remove(&earliest);
                }
            }
        }
        self.entries.insert(key, entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{fit, parse_query};
    use crate::test_support::*;
    use std::time::{Duration, Instant};

    fn put(cache: &mut Cache, name: &str, ttls: &[u32], rcode: u8, now: Instant) {
        let wire = query_with_id(name, 1, 0);
        cache.put_answer(
            &parse_query(&wire).unwrap(),
            &answer(&wire, rcode, ttls),
            now,
        );
    }

    fn found(cache: &mut Cache, name: &str, now: Instant) -> Option<Hit> {
        let wire = query_with_id(name, 1, 7);
        cache.get(&parse_query(&wire).unwrap(), now)
    }

    #[test]
    fn hit_takes_query_id_and_case_and_ages_ttl() {
        let t0 = Instant::now();
        let mut cache = Cache::default();
        let stored = query_with_id("Discord.com", 1, 0);
        cache.put_answer(
            &parse_query(&stored).unwrap(),
            &answer(&stored, 0, &[120]),
            t0,
        );
        let asked = query_with_id("discord.COM", 1, 0x1234);
        let later = t0 + Duration::from_secs(20);
        let Some(Hit::Answer(bytes)) = cache.get(&parse_query(&asked).unwrap(), later) else {
            panic!("expected a cached answer")
        };
        assert_eq!(&bytes[..2], &[0x12, 0x34]);
        assert_eq!(&bytes[12..asked.len()], &asked[12..]);
        assert_eq!(ttls(&bytes), [100]);
    }

    #[test]
    fn ttl_caps_negative_answers_and_pass_entries() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut cache = Cache::default();
        put(&mut cache, "long.example", &[600], 0, t0);
        assert!(found(&mut cache, "long.example", t0 + s(299)).is_some());
        assert!(found(&mut cache, "long.example", t0 + s(301)).is_none());

        put(&mut cache, "nodata.example", &[], 0, t0);
        assert!(found(&mut cache, "nodata.example", t0 + s(61)).is_none());

        let wire = query_with_id("pass.example", 1, 1);
        let q = parse_query(&wire).unwrap();
        cache.put_pass(&q, t0);
        assert!(matches!(cache.get(&q, t0 + s(59)), Some(Hit::Pass)));
        assert!(cache.get(&q, t0 + s(61)).is_none());

        put(&mut cache, "zero.example", &[0], 0, t0);
        assert!(found(&mut cache, "zero.example", t0).is_none());
        put(&mut cache, "nx.example", &[], 3, t0);
        assert!(found(&mut cache, "nx.example", t0).is_none());
    }

    #[test]
    fn capacity_is_1024_and_earliest_expiry_goes_first() {
        let t0 = Instant::now();
        let mut cache = Cache::default();
        put(&mut cache, "name0.example", &[100], 0, t0);
        for i in 1..CAPACITY {
            put(&mut cache, &format!("name{i}.example"), &[300], 0, t0);
        }
        put(
            &mut cache,
            &format!("name{CAPACITY}.example"),
            &[300],
            0,
            t0,
        );
        assert!(found(&mut cache, "name0.example", t0).is_none());
        assert!(found(&mut cache, "name1.example", t0).is_some());
        assert!(found(&mut cache, &format!("name{CAPACITY}.example"), t0).is_some());
    }

    #[test]
    fn expired_entries_are_dropped_before_live_ones() {
        let t0 = Instant::now();
        let mut cache = Cache::default();
        for i in 0..CAPACITY {
            put(
                &mut cache,
                &format!("name{i}.example"),
                &[if i == 5 { 300 } else { 10 }],
                0,
                t0,
            );
        }
        put(
            &mut cache,
            "late.example",
            &[100],
            0,
            t0 + Duration::from_secs(20),
        );
        assert!(found(&mut cache, "name5.example", t0 + Duration::from_secs(20)).is_some());
        assert!(found(&mut cache, "late.example", t0 + Duration::from_secs(20)).is_some());
    }

    #[test]
    fn answer_put_after_fit_truncated_it_is_not_found() {
        let t0 = Instant::now();
        let mut cache = Cache::default();
        let wire = query_with_id("big.example", 1, 0);
        let q = parse_query(&wire).unwrap();
        let mut reply = answer(&wire, 0, &[60; 100]);
        fit(&mut reply, 512);
        cache.put_answer(&q, &reply, t0);
        assert!(cache.get(&q, t0).is_none());
    }

    /// A NOERROR answer to an EDNS query for `name`, grown to exactly `len` bytes by an EDNS
    /// Padding option (RFC 7830) in its OPT record. Returns the query and the answer.
    fn padded(name: &str, len: usize) -> (Vec<u8>, Vec<u8>) {
        let wire = query(name, 1, Some((4096, false)));
        let mut reply = answer(&wire, 0, &[60]);
        // The echoed OPT record ends the reply, with an empty RDATA: its length is the last
        // two bytes. The option's code and length take 4 bytes before its zero padding.
        let rdlength = reply.len() - 2;
        let data = len - reply.len();
        reply.extend_from_slice(&12u16.to_be_bytes());
        reply.extend_from_slice(&u16::try_from(data - 4).unwrap().to_be_bytes());
        reply.resize(len, 0);
        reply[rdlength..rdlength + 2].copy_from_slice(&u16::try_from(data).unwrap().to_be_bytes());
        (wire, reply)
    }

    #[test]
    fn answers_longer_than_4096_bytes_are_not_stored() {
        let t0 = Instant::now();
        let mut cache = Cache::default();
        for (len, stored) in [(4096, true), (4097, false)] {
            let (wire, reply) = padded(&format!("size{len}.example"), len);
            assert_eq!(reply.len(), len);
            let q = parse_query(&wire).unwrap();
            assert!(cache_ttl(&reply).is_some(), "{len}");
            cache.put_answer(&q, &reply, t0);
            assert_eq!(cache.get(&q, t0).is_some(), stored, "{len}");
        }
    }

    #[test]
    fn dnssec_flags_are_part_of_the_key() {
        let t0 = Instant::now();
        let mut cache = Cache::default();
        let with_do = query("discord.com", 1, Some((1232, true)));
        cache.put_answer(
            &parse_query(&with_do).unwrap(),
            &answer(&with_do, 0, &[100]),
            t0,
        );
        let without = query("discord.com", 1, Some((1232, false)));
        assert!(cache.get(&parse_query(&without).unwrap(), t0).is_none());
        assert!(cache.get(&parse_query(&with_do).unwrap(), t0).is_some());
        let mut checking = without.clone();
        checking[3] |= 0x10;
        assert!(cache.get(&parse_query(&checking).unwrap(), t0).is_none());
    }
}
