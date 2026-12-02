//! Handoff between in-memory hosts. The fake headphone behaves like the i5
//! with multipoint off (docs/architecture.md 12.6): one host at a time, and a
//! connect from a second host fails while the first holds it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_handoff::{
    ClaimError, Claimed, Config, Conversation, Event, Handle, Msg, Network, PeerId,
};
use tokio::sync::{broadcast, mpsc};
use tokio::time::sleep;

mod common;

use common::{DEVICE, FakeAudio, HANG, Headphone, OK, REFUSE};

type Routes = Arc<Mutex<HashMap<PeerId, mpsc::Sender<(PeerId, Conversation)>>>>;

struct FakeNet {
    me: PeerId,
    routes: Routes,
}

impl Network for FakeNet {
    async fn open(&self, peer: PeerId) -> Result<Conversation, String> {
        let route = self.routes.lock().unwrap().get(&peer).cloned();
        let route = route.ok_or("unreachable")?;
        let (mine, theirs) = Conversation::pair();
        route.send((self.me, theirs)).await.map_err(|_| "closed")?;
        Ok(mine)
    }
}

struct Host {
    id: PeerId,
    handle: Handle,
    events: broadcast::Receiver<Event>,
    acquire: Arc<AtomicU8>,
}

fn id(n: u8) -> PeerId {
    PeerId([n; 32])
}

/// Hosts 1..=n, each with every other host (plus `extra`) as peers.
fn group(n: u8, extra: &[PeerId]) -> (Vec<Host>, Arc<Headphone>, Routes) {
    let headphone = Arc::new(Headphone::default());
    let routes = Routes::default();
    let ids: Vec<PeerId> = (1..=n).map(id).collect();
    let hosts = ids
        .iter()
        .map(|&me| {
            let (tx, incoming) = mpsc::channel(4);
            routes.lock().unwrap().insert(me, tx);
            let acquire = Arc::new(AtomicU8::new(OK));
            let audio = FakeAudio { me, headphone: headphone.clone(), acquire: acquire.clone() };
            let net = FakeNet { me, routes: routes.clone() };
            let peers =
                ids.iter().copied().filter(|&p| p != me).chain(extra.iter().copied()).collect();
            let handle = rose_handoff::start(audio, net, incoming, Config::new(peers));
            let events = handle.events();
            Host { id: me, handle, events, acquire }
        })
        .collect();
    (hosts, headphone, routes)
}

fn switched(r: Result<Claimed, ClaimError>) -> rose_handoff::Switched {
    match r {
        Ok(Claimed::Switched(s)) => s,
        other => panic!("expected a switch, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn claim_moves_the_audio_link_from_the_holder() {
    let (mut hosts, headphone, _) = group(2, &[]);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    let s = switched(hosts[1].handle.claim(DEVICE).await);

    assert_eq!(s.from, Some(hosts[0].id));
    assert_eq!(headphone.holder(), Some(hosts[1].id));
    assert!(s.release >= Duration::from_millis(700), "waited for the release: {s:?}");
    assert_eq!(hosts[1].events.recv().await.unwrap(), Event::In(s));
    let out = Event::Out { device: DEVICE.into(), to: hosts[1].id };
    assert_eq!(hosts[0].events.recv().await.unwrap(), out);
}

#[tokio::test(start_paused = true)]
async fn claim_without_a_holder_connects_directly() {
    let (hosts, headphone, _) = group(3, &[]);

    let s = switched(hosts[2].handle.claim(DEVICE).await);

    assert_eq!(s.from, None);
    assert_eq!(headphone.holder(), Some(hosts[2].id));
}

#[tokio::test(start_paused = true)]
async fn claim_while_holding_does_nothing() {
    let (hosts, headphone, _) = group(2, &[]);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    assert_eq!(hosts[0].handle.claim(DEVICE).await, Ok(Claimed::AlreadyHere));
}

#[tokio::test(start_paused = true)]
async fn failed_connect_gives_the_headphone_back() {
    let (mut hosts, headphone, _) = group(2, &[]);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[1].acquire.store(REFUSE, Ordering::SeqCst);

    let err = hosts[1].handle.claim(DEVICE).await.unwrap_err();

    let ClaimError::Connect { from, restored, .. } = err else { panic!("{err:?}") };
    assert_eq!((from, restored), (Some(hosts[0].id), Some(true)));
    assert_eq!(headphone.holder(), Some(hosts[0].id));
    let restored = Event::Restored { device: DEVICE.into(), peer: hosts[1].id, ok: true };
    assert_eq!(hosts[0].events.recv().await.unwrap(), restored);
}

#[tokio::test(start_paused = true)]
async fn hung_connect_times_out_and_gives_the_headphone_back() {
    let (hosts, headphone, _) = group(2, &[]);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[1].acquire.store(HANG, Ordering::SeqCst);

    let err = hosts[1].handle.claim(DEVICE).await.unwrap_err();

    let ClaimError::Connect { reason, restored, .. } = err else { panic!("{err:?}") };
    assert!(reason.contains("timed out"), "{reason}");
    assert_eq!(restored, Some(true));
    assert_eq!(headphone.holder(), Some(hosts[0].id));
}

#[tokio::test(start_paused = true)]
async fn holder_reconnects_when_the_claimer_vanishes_after_release() {
    let (mut hosts, headphone, routes) = group(1, &[]);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    let net = FakeNet { me: id(9), routes };

    let mut conv = net.open(hosts[0].id).await.unwrap();
    conv.tx.send(Msg::Claim { device: DEVICE.into() }).await.unwrap();
    assert_eq!(conv.rx.recv().await, Some(Msg::Releasing));
    assert_eq!(conv.rx.recv().await, Some(Msg::Released));
    assert_eq!(headphone.holder(), None);
    drop(conv);

    let restored = Event::Restored { device: DEVICE.into(), peer: id(9), ok: true };
    assert_eq!(hosts[0].events.recv().await.unwrap(), restored);
    assert_eq!(headphone.holder(), Some(hosts[0].id));
}

#[tokio::test(start_paused = true)]
async fn concurrent_claims_let_one_win_and_tell_the_other_busy() {
    let (hosts, headphone, _) = group(3, &[]);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    let (b, c) = tokio::join!(hosts[1].handle.claim(DEVICE), hosts[2].handle.claim(DEVICE));

    let (winner, loser) = match (&b, &c) {
        (Ok(_), Err(e)) => (hosts[1].id, e),
        (Err(e), Ok(_)) => (hosts[2].id, e),
        _ => panic!("expected one winner: {b:?} / {c:?}"),
    };
    assert!(matches!(loser, ClaimError::Busy(Some(_))), "{loser:?}");
    assert_eq!(headphone.holder(), Some(winner));
}

#[tokio::test(start_paused = true)]
async fn unreachable_and_silent_peers_do_not_delay_the_holder() {
    let silent = id(8);
    let (hosts, headphone, routes) = group(2, &[id(7), silent]);
    let (tx, _never_read) = mpsc::channel(4);
    routes.lock().unwrap().insert(silent, tx);
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    let s = switched(hosts[1].handle.claim(DEVICE).await);

    assert_eq!(s.from, Some(hosts[0].id));
    assert!(s.release < Duration::from_secs(5), "did not wait for the silent peer: {s:?}");
}

#[tokio::test(start_paused = true)]
async fn claim_while_claiming_is_busy_here() {
    let (hosts, _, _) = group(2, &[]);
    hosts[1].acquire.store(HANG, Ordering::SeqCst);

    let (first, second) = tokio::join!(hosts[1].handle.claim(DEVICE), async {
        sleep(Duration::from_millis(10)).await;
        hosts[1].handle.claim(DEVICE).await
    });

    assert!(matches!(first, Err(ClaimError::Connect { .. })), "{first:?}");
    assert_eq!(second, Err(ClaimError::Busy(None)));
}
