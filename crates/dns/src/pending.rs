//! Captured queries waiting for their verdict, in a fixed table whose tickets go stale once their
//! entry leaves it.
use std::time::{Duration, Instant};

const SLOTS: usize = 256;
/// Age at which a waiting query is given up on and its original goes out untouched.
const EXPIRY: Duration = Duration::from_secs(3);

/// Names one entry of a [`Pending`] table; once that entry is taken, expired or drained, the
/// ticket matches nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ticket {
    slot: u16,
    generation: u32,
}

/// A captured query: the original packet and its route, for passing it on untouched or for
/// answering it.
pub(crate) struct Entry<R> {
    pub(crate) packet: Vec<u8>,
    pub(crate) route: R,
    /// The client's query ID.
    pub(crate) id: u16,
    /// Longest answer the client accepts over UDP.
    pub(crate) udp_limit: usize,
}

struct Slot<R> {
    /// Counts the entries the slot has released, so tickets of earlier entries no longer match.
    generation: u32,
    held: Option<(Entry<R>, Instant)>,
}

pub(crate) struct Pending<R> {
    slots: Box<[Slot<R>]>,
}

/// Written out so that `R` (a WinDivert route has no default) needs no `Default`.
impl<R> Default for Pending<R> {
    fn default() -> Self {
        Self {
            slots: (0..SLOTS)
                .map(|_| Slot {
                    generation: 0,
                    held: None,
                })
                .collect(),
        }
    }
}

impl<R> Pending<R> {
    /// Stores `entry`, captured at `now`. `None` when all slots are taken.
    pub(crate) fn insert(&mut self, entry: Entry<R>, now: Instant) -> Option<Ticket> {
        let index = self.slots.iter().position(|slot| slot.held.is_none())?;
        let slot = &mut self.slots[index];
        slot.held = Some((entry, now));
        Some(Ticket {
            slot: u16::try_from(index).expect("256 slots"),
            generation: slot.generation,
        })
    }

    /// The ticket's entry, removed from the table. `None` when the ticket is stale.
    pub(crate) fn take(&mut self, ticket: Ticket) -> Option<Entry<R>> {
        let slot = self.slots.get_mut(usize::from(ticket.slot))?;
        if slot.generation != ticket.generation {
            return None;
        }
        release(slot)
    }

    /// Removes and returns the entries captured [`EXPIRY`] or longer before `now`.
    pub(crate) fn expired(&mut self, now: Instant) -> Vec<Entry<R>> {
        self.slots
            .iter_mut()
            .filter(|slot| {
                slot.held
                    .as_ref()
                    .is_some_and(|(_, since)| now.saturating_duration_since(*since) >= EXPIRY)
            })
            .filter_map(release)
            .collect()
    }

    /// Removes and returns every entry.
    pub(crate) fn drain(&mut self) -> Vec<Entry<R>> {
        self.slots.iter_mut().filter_map(release).collect()
    }
}

/// Empties the slot. Its generation moves on, so the entry's ticket goes stale.
fn release<R>(slot: &mut Slot<R>) -> Option<Entry<R>> {
    let (entry, _) = slot.held.take()?;
    slot.generation = slot.generation.wrapping_add(1);
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_table_is_bounded_and_rejects_stale_tickets() {
        let t0 = Instant::now();
        let entry = || Entry {
            packet: vec![1],
            route: (),
            id: 7,
            udp_limit: 512,
        };
        let mut pending = Pending::default();
        let tickets: Vec<_> = (0..256)
            .map(|_| pending.insert(entry(), t0).unwrap())
            .collect();
        assert!(pending.insert(entry(), t0).is_none());
        assert!(pending.take(tickets[0]).is_some());
        assert!(pending.take(tickets[0]).is_none());
        assert_eq!(pending.expired(t0 + Duration::from_secs(3)).len(), 255);
        assert!(pending.take(tickets[1]).is_none());
        let again = pending.insert(entry(), t0).unwrap();
        assert!(!tickets.contains(&again));
    }

    #[test]
    fn expiry_keeps_younger_entries_and_drain_empties_the_table() {
        let t0 = Instant::now();
        let entry = |id| Entry {
            packet: vec![1],
            route: (),
            id,
            udp_limit: 512,
        };
        let ids = |entries: Vec<Entry<()>>| entries.iter().map(|e| e.id).collect::<Vec<_>>();
        let mut pending = Pending::default();
        pending.insert(entry(1), t0).unwrap();
        let young = pending
            .insert(entry(2), t0 + Duration::from_secs(1))
            .unwrap();
        assert!(pending.expired(t0 + Duration::from_millis(2999)).is_empty());
        assert_eq!(ids(pending.expired(t0 + Duration::from_secs(3))), [1]);
        assert_eq!(ids(pending.drain()), [2]);
        assert!(pending.take(young).is_none());
        assert!(pending.drain().is_empty());
    }
}
