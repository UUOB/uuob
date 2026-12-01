//! Finding a device's address on the internet, without asking too often.
//!
//! iroh looks a device up before each connect to it that has no working
//! path yet. Its own DNS lookup sends up to seven queries for one answer,
//! and nothing remembers a lookup that found nothing. Here the same public
//! records are read (DNS, and HTTPS from the same server), but:
//!
//! - DNS sends one query per lookup rather than seven (the resolver may
//!   still repeat it when the server doesn't answer);
//! - an answer is kept for the record's lifetime (30 s);
//! - a lookup that found nothing is not repeated within a second, however
//!   many connects ask meanwhile.
//!
//! How often a device that can't be found is looked up at all is up to the
//! dialers, which try it less and less often (`backoff.rs`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iroh::address_lookup::{AddressLookup, Error as LookupError, Item, N0_DNS_ENDPOINT_ORIGIN_PROD};
use iroh::dns::DnsResolver;
use iroh::{Endpoint, EndpointId};
use n0_future::boxed::BoxStream;
use n0_future::{StreamExt, stream};
use tokio::time::Instant;

/// How long a found address is used without asking again: the TTL that
/// iroh publishes its records with.
const FOUND_FOR: Duration = Duration::from_secs(30);
/// How long a lookup that found nothing is answered from memory. Shorter
/// than the dialers' first wait, so a dial that is due always asks.
const FAILED_FOR: Duration = Duration::from_secs(1);

/// iroh's public lookups (`presets::N0`), each behind a cache.
pub(crate) fn add_internet_lookups(ep: &Endpoint) -> anyhow::Result<()> {
    use iroh::address_lookup::{AddressLookupBuilder, PkarrResolver};
    let services = ep.address_lookup().map_err(|e| anyhow::anyhow!("address lookup: {e}"))?;
    let pkarr = PkarrResolver::n0_dns().into_address_lookup(ep).map_err(|e| anyhow::anyhow!("pkarr lookup: {e}"))?;
    services.add(Cached::new(pkarr, "pkarr"));
    let resolver = ep.dns_resolver().map_err(|e| anyhow::anyhow!("dns resolver: {e}"))?.clone();
    services.add(Cached::new(Dns { resolver, origin: N0_DNS_ENDPOINT_ORIGIN_PROD.to_string() }, "dns"));
    Ok(())
}

/// The device's record over plain DNS: one query per lookup.
#[derive(Debug)]
struct Dns {
    resolver: DnsResolver,
    origin: String,
}

impl AddressLookup for Dns {
    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, LookupError>>> {
        let (resolver, origin) = (self.resolver.clone(), self.origin.clone());
        let lookup = async move {
            resolver
                .lookup_endpoint_by_id(&id, &origin)
                .await
                .map(|info| Item::new(info, "dns", None))
                .map_err(|e| LookupError::from_err("dns", e))
        };
        Some(stream::once_future(lookup).boxed())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("not found a moment ago; not asking again yet")]
struct NotYet;

#[derive(Debug)]
#[derive(Default)]
struct State {
    found: HashMap<EndpointId, (Instant, Vec<Item>)>,
    failed: HashMap<EndpointId, Instant>,
}

/// Another lookup, with its answers and failures remembered.
#[derive(Debug)]
pub(crate) struct Cached<L> {
    inner: L,
    source: &'static str,
    state: Arc<Mutex<State>>,
}

impl<L> Cached<L> {
    pub(crate) fn new(inner: L, source: &'static str) -> Self {
        Cached { inner, source, state: Arc::new(Mutex::new(State::default())) }
    }
}

impl<L: AddressLookup> AddressLookup for Cached<L> {
    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, LookupError>>> {
        let now = Instant::now();
        {
            let mut s = self.state.lock().unwrap();
            if let Some((at, items)) = s.found.get(&id)
                && now.duration_since(*at) < FOUND_FOR
            {
                return Some(stream::iter(items.clone().into_iter().map(Ok)).boxed());
            }
            if s.failed.get(&id).is_some_and(|at| now.duration_since(*at) < FAILED_FOR) {
                return Some(stream::once(Err(LookupError::from_err(self.source, NotYet))).boxed());
            }
            s.found.retain(|_, (at, _)| now.duration_since(*at) < FOUND_FOR);
            s.failed.retain(|_, at| now.duration_since(*at) < FAILED_FOR);
        }
        let asked = self.inner.resolve(id)?;
        let state = self.state.clone();
        let remember = async move {
            let results: Vec<_> = asked.collect().await;
            let items: Vec<Item> = results.iter().filter_map(|r| r.as_ref().ok().cloned()).collect();
            let mut s = state.lock().unwrap();
            if items.is_empty() {
                s.failed.insert(id, Instant::now());
            } else {
                s.failed.remove(&id);
                s.found.insert(id, (Instant::now(), items));
            }
            stream::iter(results)
        };
        Some(stream::once_future(remember).flatten().boxed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Finds nothing, and counts how often it was asked.
    #[derive(Debug, Clone, Default)]
    struct Nothing(Arc<AtomicUsize>);

    impl AddressLookup for Nothing {
        fn resolve(&self, _: EndpointId) -> Option<BoxStream<Result<Item, LookupError>>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Some(stream::once(Err(LookupError::from_err("test", NotYet))).boxed())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn every_due_dial_asks() {
        use crate::backoff::{Backoff, Policy};
        let asked = Nothing::default();
        let cached = Cached::new(asked.clone(), "test");
        let id = iroh::SecretKey::from_bytes(&[1; 32]).public();
        let mut dial = Backoff::new(Policy::PEERS);
        let mut dials = 0;
        // The dialer woken every 100 ms for ten minutes.
        for _ in 0..6000 {
            let now = tokio::time::Instant::now();
            if dial.due(&id, now) {
                dials += 1;
                let _: Vec<_> = cached.resolve(id).unwrap().collect().await;
                // Not failed from memory: the wait outlasts the cache.
                assert_eq!(asked.0.load(Ordering::SeqCst), dials, "dial {dials} asked");
                dial.failed(&id, now);
            }
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        assert!((8..=12).contains(&dials), "{dials} dials");
    }

    #[tokio::test(start_paused = true)]
    async fn many_lookups_at_once_ask_once_a_second() {
        let asked = Nothing::default();
        let cached = Cached::new(asked.clone(), "test");
        let id = iroh::SecretKey::from_bytes(&[1; 32]).public();
        // Every 10 ms for ten seconds.
        for _ in 0..1000 {
            let results: Vec<_> = cached.resolve(id).unwrap().collect().await;
            assert!(results.iter().all(|r| r.is_err()));
            tokio::time::advance(Duration::from_millis(10)).await;
        }
        let n = asked.0.load(Ordering::SeqCst);
        assert!((9..=11).contains(&n), "asked {n} times");
    }
}
