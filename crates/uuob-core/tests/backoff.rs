//! A device that can't be reached is tried a bounded number of times, and
//! is connected again as soon as it is back. (Its own test binary: it
//! counts log lines through a global subscriber.)

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tempfile::TempDir;
use uuob_core::*;

/// Counts the connect attempts that failed, from the log.
#[derive(Clone)]
struct Failures(Arc<AtomicUsize>);

impl Write for Failures {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        // One line per attempt; not the one-off "can't reach device" note.
        let text = String::from_utf8_lossy(line);
        if text.contains("connect failed") && !text.contains("can't reach") {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
        Ok(line.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn node(dir: &TempDir, name: &str, net: &MemoryLookup) -> Node {
    let cfg = Config {
        data_dir: dir.path().to_path_buf(),
        device_name: name.into(),
        platform: "linux".into(),
        version: "0.5.0".into(),
        net: NetMode::Local(net.clone()),
    };
    Node::open(cfg).await.unwrap()
}

#[tokio::test]
async fn an_unreachable_device_is_tried_a_bounded_number_of_times() {
    let failures = Failures(Arc::new(AtomicUsize::new(0)));
    let count = failures.0.clone();
    tracing_subscriber::fmt().with_env_filter("uuob_core=trace").with_writer(move || failures.clone()).init();

    let net = MemoryLookup::new();
    let (da, db) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let a = node(&da, "A", &net).await;
    let b = node(&db, "B", &net).await;
    let invite = a.create_invite().await.unwrap();
    b.join(&invite.code).await.unwrap();
    assert!(a.wait_for_peer(b.id(), Duration::from_secs(10)).await, "peers connect");

    // B goes away for good: nothing can find it any more. A starts afresh,
    // so it has no old path to B either, and each try fails at once.
    let b_id = b.id();
    b.shutdown().await;
    drop(b);
    net.remove_endpoint_info(b_id);
    a.shutdown().await;
    drop(a);
    let a = node(&da, "A", &net).await;

    // Meanwhile A's network document changes every 50 ms, and each change
    // wakes the dialer. Without backoff that is a try per change, ~400.
    let start = count.load(Ordering::SeqCst);
    for i in 0..400 {
        a.set_device_name(&format!("A {i}")).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let tries = count.load(Ordering::SeqCst) - start;
    // Waits of 2, 4, 8 s (halved at most by jitter) fit at most about
    // five tries into twenty seconds.
    assert!((2..=8).contains(&tries), "{tries} connect attempts in 20 s");

    // B comes back and dials A itself: they connect at once, without A
    // waiting out its backoff.
    let b = node(&db, "B", &net).await;
    assert!(a.wait_for_peer(b.id(), Duration::from_secs(10)).await, "B reconnects");
}
