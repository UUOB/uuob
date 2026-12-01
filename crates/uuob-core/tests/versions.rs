//! Each device's UUOB version, and updates one device asks of another.

use std::time::Duration;

use tempfile::TempDir;
use uuob_core::*;

async fn node(dir: &TempDir, name: &str, version: &str, net: &MemoryLookup) -> Node {
    Node::open(Config {
        data_dir: dir.path().to_path_buf(),
        device_name: name.into(),
        platform: "linux".into(),
        version: version.into(),
        net: NetMode::Local(net.clone()),
    })
    .await
    .unwrap()
}

async fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for: {what}");
}

async fn pair(a: &Node, b: &Node) {
    let invite = a.create_invite().await.unwrap();
    b.join(&invite.code).await.unwrap();
    assert!(a.wait_for_peer(b.id(), Duration::from_secs(10)).await, "peers connect");
}

fn version_of(on: &Node, of: &Node) -> Option<String> {
    on.devices().into_iter().find(|d| d.id == of.id().to_string())?.version
}

fn update_of(on: &Node, of: &Node) -> Option<UpdateRequest> {
    on.devices().into_iter().find(|d| d.id == of.id().to_string())?.update
}

#[tokio::test]
async fn devices_see_each_others_versions() {
    let net = MemoryLookup::new();
    let (da, db) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let a = node(&da, "Pi", "0.5.2", &net).await;
    let b = node(&db, "Mac", "0.5.10", &net).await;
    pair(&a, &b).await;
    eventually("A sees B's version", || version_of(&a, &b).as_deref() == Some("0.5.10")).await;
    eventually("B sees A's version", || version_of(&b, &a).as_deref() == Some("0.5.2")).await;

    // Rewriting a device's record (as devices on older versions do, whole)
    // leaves its version alone: versions are kept apart.
    b.set_keeper(&a.id().to_string(), true).unwrap();
    eventually("A becomes a storage device", || a.devices().iter().any(|d| d.is_self && d.keeper)).await;
    assert_eq!(version_of(&b, &a).as_deref(), Some("0.5.2"));
}

#[tokio::test]
async fn an_update_request_is_announced_once() {
    let net = MemoryLookup::new();
    let (da, db) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let a = node(&da, "Pi", "0.5.2", &net).await;
    let b = node(&db, "Mac", "0.5.3", &net).await;
    pair(&a, &b).await;
    eventually("B sees A's version", || version_of(&b, &a).is_some()).await;
    let mut events = a.subscribe();

    // "Update all" asks only the devices behind: A, not B itself.
    let asked = b.request_update(&[], "0.5.3").unwrap();
    assert_eq!(asked, vec![a.id().to_string()]);

    // The network document keeps changing (here: B's name, every 50 ms) while
    // the request stands; A hears of the request once.
    let count = |events: &mut tokio::sync::broadcast::Receiver<Event>| {
        let mut n = 0;
        while let Ok(e) = events.try_recv() {
            if let Event::UpdateRequested { to } = e {
                assert_eq!(to, "0.5.3");
                n += 1;
            }
        }
        n
    };
    let mut announced = 0;
    for i in 0..40 {
        b.set_device_name(&format!("Mac {i}")).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        announced += count(&mut events);
    }
    a.announce_update();
    announced += count(&mut events);
    assert_eq!(announced, 1, "one announcement for one request");

    // How it went reaches the device that asked; a failed request waits for
    // someone to ask again, and then is announced again.
    a.update_outcome("No newer version is published for this device yet.").unwrap();
    eventually("B sees the outcome", || update_of(&b, &a).and_then(|u| u.outcome).is_some()).await;
    a.announce_update();
    assert_eq!(count(&mut events), 0);
    tokio::time::sleep(Duration::from_millis(5)).await;
    b.request_update(&[a.id().to_string()], "0.5.3").unwrap();
    eventually("asked again", || {
        announced += count(&mut events);
        announced == 2
    })
    .await;
}

#[tokio::test]
async fn a_request_is_done_once_the_device_runs_that_version() {
    let net = MemoryLookup::new();
    let (da, db) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let a = node(&da, "Pi", "0.5.2", &net).await;
    let b = node(&db, "Mac", "0.5.3", &net).await;
    pair(&a, &b).await;
    eventually("B sees A's version", || version_of(&b, &a).is_some()).await;
    b.request_update(&[a.id().to_string()], "0.5.3").unwrap();
    eventually("A sees the request", || update_of(&a, &a).is_some()).await;
    assert!(b.request_update(&[], "not a version").is_err());

    // A restarts as 0.5.3: the request is done, and A isn't asked again.
    a.shutdown().await;
    drop(a);
    let a = node(&da, "Pi", "0.5.3", &net).await;
    let mut events = a.subscribe();
    a.announce_update();
    eventually("B sees A's new version", || version_of(&b, &a).as_deref() == Some("0.5.3")).await;
    assert!(update_of(&b, &a).is_none());
    while let Ok(e) = events.try_recv() {
        assert!(!matches!(e, Event::UpdateRequested { .. }), "nothing announced");
    }
    assert!(b.request_update(&[], "0.5.3").unwrap().is_empty());
}

#[tokio::test]
async fn a_device_that_doesnt_say_its_version_isnt_asked() {
    let net = MemoryLookup::new();
    let (da, db) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    // "dev" isn't a version: like a device from before versions were shared,
    // nothing compares it, so it is never counted as behind.
    let a = node(&da, "Pi", "dev", &net).await;
    let b = node(&db, "Mac", "0.5.3", &net).await;
    pair(&a, &b).await;
    eventually("B sees A", || version_of(&b, &a).is_some()).await;
    assert!(b.request_update(&[], "0.5.3").unwrap().is_empty());
}

#[tokio::test]
async fn only_the_uuob_app_may_ask_for_updates() {
    let net = MemoryLookup::new();
    let dir = TempDir::new().unwrap();
    let a = node(&dir, "Pi", "0.5.2", &net).await;
    for client in [Client::App("tasks".into()), Client::Ai("assistant".into())] {
        let asked = a.call(&client, "request_update", serde_json::json!({ "to": "0.5.3" })).await;
        assert!(matches!(asked, Err(Error::PermissionDenied(_))), "{client:?} may not ask");
        let told = a.call(&client, "update_outcome", serde_json::json!({ "outcome": "installing" })).await;
        assert!(matches!(told, Err(Error::PermissionDenied(_))), "{client:?} may not answer");
    }
}
