//! Temporary per-connection profiles for the service's own test connections. Every other
//! connection keeps the engine's profile, so measuring never changes the user's traffic.
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};
use taira_protocol::Profile;

/// What the engine does with a test connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Packets go on unchanged.
    Untouched,
    /// This profile is used instead of the engine's.
    Use(Profile),
}

/// A local TCP port. The same number can be in use for IPv4 and IPv6 at once.
type Port = (bool, u16);

/// Rules by local TCP port.
#[derive(Default)]
pub struct ProbeRules {
    /// Number of rules, so the packet thread skips the lock while nothing is measured.
    active: AtomicUsize,
    rules: Mutex<HashMap<Port, Rule>>,
}

impl ProbeRules {
    /// Applies `rule` to the port of `local` until the returned hold is dropped. Take the hold
    /// after the port is bound and before the connection is opened.
    pub fn hold(self: &Arc<Self>, local: SocketAddr, rule: Rule) -> RuleHold {
        let port = (local.is_ipv6(), local.port());
        let mut rules = self.rules();
        rules.insert(port, rule);
        self.active.store(rules.len(), Ordering::Release);
        RuleHold {
            rules: Arc::clone(self),
            port,
        }
    }

    pub(crate) fn get(&self, ipv6: bool, port: u16) -> Option<Rule> {
        if self.active.load(Ordering::Acquire) == 0 {
            return None;
        }
        self.rules().get(&(ipv6, port)).copied()
    }

    fn rules(&self) -> MutexGuard<'_, HashMap<Port, Rule>> {
        self.rules.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Removes its rule on drop.
pub struct RuleHold {
    rules: Arc<ProbeRules>,
    port: Port,
}

impl Drop for RuleHold {
    fn drop(&mut self) {
        let mut rules = self.rules.rules();
        rules.remove(&self.port);
        self.rules.active.store(rules.len(), Ordering::Release);
    }
}
