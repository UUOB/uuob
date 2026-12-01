//! When to try an unreachable peer again.
//!
//! Every connect to a device starts with a lookup of its address (a few DNS
//! queries, or an HTTPS request). A device that is switched off, or one that
//! no longer exists, would otherwise be looked up on every round of the
//! dialer, and faster still once DNS itself starts failing. So each peer
//! that could not be reached waits longer before the next try: about two
//! seconds, then twice that each time, up to `cap`. Reaching it, or it
//! reaching us, starts it over. A peer unreachable for `dormant_after` is
//! only tried every `dormant_every`; it is never removed (a device may be
//! away for weeks), and it can still connect to us at any time.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

use rand::Rng;
use tokio::time::Instant;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Policy {
    pub first: Duration,
    pub cap: Duration,
    /// After this long without success, try only every `dormant_every`.
    pub dormant_after: Option<Duration>,
    pub dormant_every: Duration,
}

impl Policy {
    /// Devices to keep a sync connection with. The first wait, even with
    /// jitter, is longer than a failed lookup is remembered (`lookup.rs`),
    /// so every try really asks.
    pub const PEERS: Policy = Policy {
        first: Duration::from_secs(2),
        cap: Duration::from_secs(5 * 60),
        dormant_after: Some(Duration::from_secs(24 * 60 * 60)),
        dormant_every: Duration::from_secs(60 * 60),
    };
    /// An app on a device without UUOB asking for one of the user's devices:
    /// someone may be waiting, so it never waits longer than a minute.
    pub const APP_LINK: Policy =
        Policy { first: Duration::from_secs(3), cap: Duration::from_secs(60), dormant_after: None, dormant_every: Duration::ZERO };

    /// The wait after `failures` failures in a row, before jitter.
    fn delay(&self, failures: u32, unreachable_for: Duration) -> Duration {
        if self.dormant_after.is_some_and(|d| unreachable_for >= d) {
            return self.dormant_every.max(self.cap);
        }
        let doublings = failures.saturating_sub(1).min(31);
        self.first.saturating_mul(1u32 << doublings).min(self.cap)
    }
}

/// What changed for a peer, worth one line in the log.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// Nothing new: it was already being retried less often.
    None,
    /// The first failure: it is now retried less and less often.
    BackedOff,
    /// Unreachable for `dormant_after`: from now on it is tried rarely.
    Dormant,
}

#[derive(Debug)]
struct Retry {
    failures: u32,
    next: Instant,
    since: Instant,
    dormant: bool,
}

#[derive(Debug)]
pub(crate) struct Backoff<K> {
    policy: Policy,
    peers: HashMap<K, Retry>,
}

impl<K: Hash + Eq + Clone> Backoff<K> {
    pub fn new(policy: Policy) -> Self {
        Backoff { policy, peers: HashMap::new() }
    }

    /// May `k` be tried now?
    pub fn due(&self, k: &K, now: Instant) -> bool {
        self.peers.get(k).is_none_or(|r| now >= r.next)
    }

    /// When the next waiting peer is due, if any is waiting.
    #[cfg(test)]
    pub fn next_due(&self) -> Option<Instant> {
        self.peers.values().map(|r| r.next).min()
    }

    /// A try at `k` failed: it waits before the next one.
    pub fn failed(&mut self, k: &K, now: Instant) -> Change {
        let policy = self.policy;
        let r = self.peers.entry(k.clone()).or_insert(Retry { failures: 0, next: now, since: now, dormant: false });
        r.failures = r.failures.saturating_add(1);
        let unreachable_for = now.saturating_duration_since(r.since);
        let delay = policy.delay(r.failures, unreachable_for);
        // Between half and all of the delay, so that devices that lost the
        // same peer at the same moment don't all try again together.
        let jittered = delay.mul_f64(rand::thread_rng().gen_range(0.5..=1.0));
        r.next = now + jittered;
        let dormant = policy.dormant_after.is_some_and(|d| unreachable_for >= d);
        if r.failures == 1 {
            Change::BackedOff
        } else if dormant && !r.dormant {
            r.dormant = true;
            Change::Dormant
        } else {
            Change::None
        }
    }

    /// `k` was reached (or reached us). Returns whether it had been failing.
    pub fn reached(&mut self, k: &K) -> bool {
        self.peers.remove(k).is_some()
    }

    /// Try every waiting peer once more, now: this device's own network
    /// changed or came back, so their failures say little about now. A peer
    /// that fails again waits as long as before, so this can't start a storm.
    /// Dormant peers stay as they are unless `dormant_too`.
    pub fn retry_now(&mut self, now: Instant, dormant_too: bool) {
        for r in self.peers.values_mut() {
            if dormant_too || !r.dormant {
                r.next = r.next.min(now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dialer whose every try fails at once, woken as often as it likes
    /// (here every 100 ms, as a network document that changes all the time
    /// would): the number of tries in a window stays small.
    fn tries_in(window: Duration, policy: Policy) -> usize {
        let start = Instant::now();
        let mut b = Backoff::new(policy);
        let mut tries = 0;
        let mut now = start;
        while now < start + window {
            if b.due(&"peer", now) {
                tries += 1;
                b.failed(&"peer", now);
            }
            now += Duration::from_millis(100);
        }
        tries
    }

    #[test]
    fn an_unreachable_peer_is_tried_a_bounded_number_of_times() {
        // Without backoff that is 6000 tries in ten minutes.
        let ten_min = tries_in(Duration::from_secs(600), Policy::PEERS);
        // Waits of 2, 4 … 256 s, halved at most by jitter: the ninth try
        // comes between 4 and 9 minutes in, then one every 2.5–5 minutes.
        assert!((8..=12).contains(&ten_min), "{ten_min} tries in ten minutes");
        let hour = tries_in(Duration::from_secs(3600), Policy::PEERS);
        assert!(hour <= 33, "{hour} tries in an hour");
    }

    #[test]
    fn a_long_gone_peer_is_tried_hourly() {
        let mut b = Backoff::new(Policy::PEERS);
        let start = Instant::now();
        let mut now = start;
        let mut changes = vec![];
        let mut tries_on_day_two = 0;
        while now < start + Duration::from_secs(48 * 3600) {
            if b.due(&"peer", now) {
                if now >= start + Duration::from_secs(25 * 3600) {
                    tries_on_day_two += 1;
                }
                let c = b.failed(&"peer", now);
                if c != Change::None {
                    changes.push(c);
                }
            }
            now += Duration::from_secs(1);
        }
        // Logged once when it began, once when it went quiet; never again.
        assert_eq!(changes, [Change::BackedOff, Change::Dormant]);
        // Every 30–60 min over 23 hours.
        assert!((23..=47).contains(&tries_on_day_two), "{tries_on_day_two}");
    }

    #[test]
    fn reaching_a_peer_starts_over() {
        let mut b = Backoff::new(Policy::PEERS);
        let now = Instant::now();
        for i in 0..10 {
            b.failed(&"peer", now + Duration::from_secs(i));
        }
        assert!(!b.due(&"peer", now + Duration::from_secs(11)));
        assert!(b.reached(&"peer"));
        assert!(b.due(&"peer", now + Duration::from_secs(11)));
        assert_eq!(b.failed(&"peer", now + Duration::from_secs(11)), Change::BackedOff);
        assert!(b.next_due().unwrap() <= now + Duration::from_secs(13));
        assert!(!b.reached(&"other"));
    }

    #[test]
    fn a_network_change_tries_once_more_without_forgetting() {
        let mut b = Backoff::new(Policy::PEERS);
        let now = Instant::now();
        for i in 0..8 {
            b.failed(&"peer", now + Duration::from_secs(i));
        }
        let later = now + Duration::from_secs(10);
        assert!(!b.due(&"peer", later));
        b.retry_now(later, false);
        assert!(b.due(&"peer", later));
        // Failing again, it waits as long as it already did, not two seconds.
        b.failed(&"peer", later);
        assert!(!b.due(&"peer", later + Duration::from_secs(60)));
    }

    #[test]
    fn the_wait_doubles_up_to_the_cap() {
        let p = Policy::PEERS;
        let d: Vec<u64> = (1..=11).map(|n| p.delay(n, Duration::ZERO).as_secs()).collect();
        assert_eq!(d, [2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300]);
        assert_eq!(p.delay(50, Duration::from_secs(25 * 3600)), Duration::from_secs(3600));
    }
}
