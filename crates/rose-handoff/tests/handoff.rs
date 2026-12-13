//! Groups of in-memory hosts (`docs/architecture.md` 7.4): roster sync,
//! online state, holders, and handoff. The fake headphone behaves like the i5
//! with multipoint off (`docs/hardware-log.md`): one host at a time, and a
//! connect from a second host fails while the first holds it. The fake
//! network accepts a conversation only from hosts the receiving node named,
//! like the iroh adapter, and can cut a host off.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_handoff::{
    ClaimError, Claimed, Config, Conversation, Event, Frame, GroupView, Handle, Held, Network,
    Outcome, PeerId, RemoteCommand, RemoteError, Roster, SessionView,
};
use rose_session::Mac;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::{sleep, timeout};

mod common;

use common::{FakeAudio, HANG, Headphone, MAC, OK, REFUSE, i5};

struct World {
    routes: Mutex<HashMap<PeerId, mpsc::Sender<(PeerId, Conversation)>>>,
    accepts: Mutex<HashMap<PeerId, HashSet<PeerId>>>,
    /// Hosts cut off: no new conversations, and their open ones end.
    down: watch::Sender<HashSet<PeerId>>,
    /// Every conversation opened: from, to, and its first frame as JSON.
    opened: Arc<Mutex<Vec<(PeerId, PeerId, String)>>>,
}

impl World {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            routes: Default::default(),
            accepts: Default::default(),
            down: watch::Sender::new(HashSet::new()),
            opened: Default::default(),
        })
    }

    fn cut(&self, peer: PeerId) {
        self.down.send_modify(|d| {
            d.insert(peer);
        });
    }

    fn heal(&self, peer: PeerId) {
        self.down.send_modify(|d| {
            d.remove(&peer);
        });
    }

    /// The hosts `from` sent a claim to.
    fn claims_from(&self, from: PeerId) -> Vec<PeerId> {
        let opened = self.opened.lock().unwrap();
        opened
            .iter()
            .filter(|(f, _, first)| *f == from && first.contains("Claim"))
            .map(|o| o.1)
            .collect()
    }
}

struct FakeNet {
    me: PeerId,
    world: Arc<World>,
}

impl Network for FakeNet {
    async fn open(&self, peer: PeerId) -> Result<Conversation, String> {
        let (me, world) = (self.me, &self.world);
        if world.down.borrow().iter().any(|d| *d == me || *d == peer) {
            return Err("unreachable".into());
        }
        let accepted = world.accepts.lock().unwrap().get(&peer).is_some_and(|a| a.contains(&me));
        if !accepted {
            return Err("not in the group".into());
        }
        let route = world.routes.lock().unwrap().get(&peer).cloned().ok_or("unreachable")?;
        let (mine, near) = Conversation::pair();
        let (far, theirs) = Conversation::pair();
        route.send((me, theirs)).await.map_err(|_| "closed")?;
        relay(world, me, peer, near, far);
        Ok(mine)
    }

    fn set_members(&self, members: Vec<PeerId>) {
        self.world.accepts.lock().unwrap().insert(self.me, members.into_iter().collect());
    }
}

/// Carries frames between the two halves until either host is cut off.
fn relay(world: &World, from: PeerId, to: PeerId, near: Conversation, far: Conversation) {
    let carry = |mut rx: mpsc::Receiver<Frame>, tx: mpsc::Sender<Frame>, log: bool| {
        let mut down = world.down.subscribe();
        let opened = world.opened.clone();
        tokio::spawn(async move {
            let mut first = log;
            loop {
                tokio::select! {
                    frame = rx.recv() => {
                        let Some(frame) = frame else { break };
                        if std::mem::take(&mut first) {
                            let json = serde_json::to_string(&frame).unwrap();
                            opened.lock().unwrap().push((from, to, json));
                        }
                        if tx.send(frame).await.is_err() {
                            break;
                        }
                    }
                    Ok(()) = down.changed() => {
                        if down.borrow().iter().any(|d| *d == from || *d == to) {
                            break;
                        }
                    }
                }
            }
        });
    };
    carry(near.rx, far.tx, true);
    carry(far.rx, near.tx, false);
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

fn name(peer: PeerId) -> String {
    format!("host {}", peer.0[0])
}

fn start(world: &Arc<World>, headphone: &Arc<Headphone>, me: PeerId, roster: Roster) -> Host {
    let (tx, incoming) = mpsc::channel(4);
    world.routes.lock().unwrap().insert(me, tx);
    let acquire = Arc::new(AtomicU8::new(OK));
    let audio = FakeAudio { me, headphone: headphone.clone(), acquire: acquire.clone() };
    let net = FakeNet { me, world: world.clone() };
    let handle = rose_handoff::start(audio, net, incoming, me, name(me), roster, Config::default());
    let events = handle.events();
    Host { id: me, handle, events, acquire }
}

/// A roster with `members`, written by the first, and the headphone.
fn roster(members: &[PeerId]) -> Roster {
    let mut roster = Roster::default();
    for &peer in members {
        roster.set_member(members[0], peer, rose_handoff::Member { name: name(peer) });
    }
    roster.set_headphone(members[0], MAC, i5());
    roster
}

/// Hosts 1..=n, paired, plus roster members `extra` that never run a node.
async fn group(n: u8, extra: &[PeerId]) -> (Vec<Host>, Arc<Headphone>, Arc<World>) {
    let (world, headphone) = (World::new(), Arc::new(Headphone::default()));
    let ids: Vec<PeerId> = (1..=n).map(id).collect();
    let all: Vec<PeerId> = ids.iter().chain(extra).copied().collect();
    let hosts: Vec<Host> =
        ids.iter().map(|&me| start(&world, &headphone, me, roster(&all))).collect();
    for host in &hosts {
        until(host, |v| ids.iter().all(|p| online(v, *p))).await;
    }
    (hosts, headphone, world)
}

async fn until(host: &Host, done: impl Fn(&GroupView) -> bool) {
    let mut view = host.handle.view();
    let waited = timeout(Duration::from_secs(120), view.wait_for(|v| done(v))).await.is_ok();
    assert!(waited, "{} never got there: {:?}", name(host.id), *view.borrow());
}

fn online(view: &GroupView, peer: PeerId) -> bool {
    view.members.iter().any(|m| m.peer == peer && m.online)
}

fn members(view: &GroupView) -> Vec<PeerId> {
    view.members.iter().map(|m| m.peer).collect()
}

fn holder(view: &GroupView, mac: Mac) -> Option<PeerId> {
    view.headphones.iter().find(|h| h.mac == mac)?.holder
}

fn holding(mac: Mac) -> Vec<Held> {
    vec![Held { mac, session: None }]
}

fn switched(r: Result<Claimed, ClaimError>) -> rose_handoff::Switched {
    match r {
        Ok(Claimed::Switched(s)) => s,
        other => panic!("expected a switch, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn members_learn_of_each_other_through_any_member() {
    let (world, headphone) = (World::new(), Arc::new(Headphone::default()));
    let (a, b, c) = (id(1), id(2), id(3));
    let a_host = start(&world, &headphone, a, roster(&[a, b]));
    let _b_host = start(&world, &headphone, b, roster(&[b, a, c]));
    let c_host = start(&world, &headphone, c, roster(&[c, b]));

    until(&a_host, |v| online(v, c)).await;
    until(&c_host, |v| online(v, a)).await;
}

#[tokio::test(start_paused = true)]
async fn every_member_sees_who_holds_a_headphone() {
    let (hosts, _, _) = group(3, &[]).await;

    hosts[0].handle.publish(holding(MAC));

    until(&hosts[2], |v| holder(v, MAC) == Some(hosts[0].id)).await;
    hosts[0].handle.publish(Vec::new());
    until(&hosts[2], |v| holder(v, MAC).is_none()).await;
}

#[tokio::test(start_paused = true)]
async fn a_member_cut_off_shows_offline_and_holds_nothing() {
    let (hosts, _, world) = group(2, &[]).await;
    hosts[1].handle.publish(holding(MAC));
    until(&hosts[0], |v| holder(v, MAC) == Some(hosts[1].id)).await;

    world.cut(hosts[1].id);

    until(&hosts[0], |v| !online(v, hosts[1].id) && holder(v, MAC).is_none()).await;
}

#[tokio::test(start_paused = true)]
async fn a_removal_reaches_every_member_and_the_removed_host_leaves() {
    let (hosts, _, _) = group(3, &[]).await;
    let (a, b, c) = (hosts[0].id, hosts[1].id, hosts[2].id);

    hosts[0].handle.remove(c);

    until(&hosts[1], |v| members(v) == [a, b]).await;
    until(&hosts[2], |v| members(v) == [c] && v.headphones.is_empty()).await;
}

#[tokio::test(start_paused = true)]
async fn a_host_removed_while_offline_learns_it_when_back() {
    let (hosts, _, world) = group(3, &[]).await;
    let (a, b, c) = (hosts[0].id, hosts[1].id, hosts[2].id);
    world.cut(c);
    until(&hosts[0], |v| !online(v, c)).await;

    hosts[0].handle.remove(c);
    until(&hosts[1], |v| members(v) == [a, b]).await;
    world.heal(c);

    until(&hosts[2], |v| members(v) == [c]).await;
}

#[tokio::test(start_paused = true)]
async fn writes_on_both_sides_of_a_partition_meet_when_it_heals() {
    let (hosts, _, world) = group(3, &[]).await;
    let b = hosts[1].id;
    let other = Mac([0xAA, 0, 0, 0, 0, 0x01]);
    world.cut(b);
    until(&hosts[0], |v| !online(v, b)).await;

    hosts[0].handle.rename("laptop".into());
    hosts[1].handle.add_headphone(other, i5());
    world.heal(b);
    hosts[1].handle.redial();

    for host in &hosts {
        until(host, |v| {
            v.members[0].name == "laptop" && v.headphones.iter().any(|h| h.mac == other)
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn claim_moves_the_audio_link_from_the_holder() {
    let (mut hosts, headphone, _) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    let s = switched(hosts[1].handle.claim(MAC).await);

    assert_eq!(s.from, Some(hosts[0].id));
    assert_eq!(headphone.holder(), Some(hosts[1].id));
    assert!(s.release >= Duration::from_millis(700), "waited for the release: {s:?}");
    assert_eq!(hosts[1].events.recv().await.unwrap(), Event::In(s));
    let out = Event::Out { mac: MAC, to: hosts[1].id };
    assert_eq!(hosts[0].events.recv().await.unwrap(), out);
}

#[tokio::test(start_paused = true)]
async fn claim_asks_only_the_member_that_says_it_holds() {
    let (hosts, headphone, world) = group(3, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[2], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    let s = switched(hosts[2].handle.claim(MAC).await);

    assert_eq!(s.from, Some(hosts[0].id));
    assert_eq!(world.claims_from(hosts[2].id), [hosts[0].id]);
}

#[tokio::test(start_paused = true)]
async fn claim_finds_the_real_holder_when_what_members_say_is_stale() {
    let (hosts, headphone, world) = group(3, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[1].id);
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[2], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    let s = switched(hosts[2].handle.claim(MAC).await);

    assert_eq!(s.from, Some(hosts[1].id));
    assert_eq!(world.claims_from(hosts[2].id), [hosts[0].id, hosts[1].id]);
}

#[tokio::test(start_paused = true)]
async fn claim_without_a_holder_connects_directly() {
    let (hosts, headphone, _) = group(3, &[]).await;

    let s = switched(hosts[2].handle.claim(MAC).await);

    assert_eq!(s.from, None);
    assert_eq!(headphone.holder(), Some(hosts[2].id));
}

#[tokio::test(start_paused = true)]
async fn claim_while_holding_does_nothing() {
    let (hosts, headphone, _) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    assert_eq!(hosts[0].handle.claim(MAC).await, Ok(Claimed::AlreadyHere));
}

#[tokio::test(start_paused = true)]
async fn failed_connect_gives_the_headphone_back() {
    let (mut hosts, headphone, _) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[1].acquire.store(REFUSE, Ordering::SeqCst);

    let err = hosts[1].handle.claim(MAC).await.unwrap_err();

    let ClaimError::Connect { from, restored, .. } = err else { panic!("{err:?}") };
    assert_eq!((from, restored), (Some(hosts[0].id), Some(true)));
    assert_eq!(headphone.holder(), Some(hosts[0].id));
    let restored = Event::Restored { mac: MAC, peer: hosts[1].id, ok: true };
    assert_eq!(hosts[0].events.recv().await.unwrap(), restored);
}

#[tokio::test(start_paused = true)]
async fn hung_connect_times_out_and_gives_the_headphone_back() {
    let (hosts, headphone, _) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[1].acquire.store(HANG, Ordering::SeqCst);

    let err = hosts[1].handle.claim(MAC).await.unwrap_err();

    let ClaimError::Connect { reason, restored, .. } = err else { panic!("{err:?}") };
    assert!(reason.contains("timed out"), "{reason}");
    assert_eq!(restored, Some(true));
    assert_eq!(headphone.holder(), Some(hosts[0].id));
}

#[tokio::test(start_paused = true)]
async fn holder_reconnects_when_the_claimer_vanishes_after_release() {
    let (mut hosts, headphone, world) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[1].acquire.store(HANG, Ordering::SeqCst);
    let claimer = hosts[1].handle.clone();
    tokio::spawn(async move { claimer.claim(MAC).await });
    while headphone.holder().is_some() {
        sleep(Duration::from_millis(50)).await;
    }

    world.cut(hosts[1].id);

    let restored = Event::Restored { mac: MAC, peer: hosts[1].id, ok: true };
    assert_eq!(hosts[0].events.recv().await.unwrap(), restored);
    assert_eq!(headphone.holder(), Some(hosts[0].id));
}

#[tokio::test(start_paused = true)]
async fn concurrent_claims_let_one_win_and_tell_the_other_busy() {
    let (hosts, headphone, _) = group(3, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    let (b, c) = tokio::join!(hosts[1].handle.claim(MAC), hosts[2].handle.claim(MAC));

    let (winner, loser) = match (&b, &c) {
        (Ok(_), Err(e)) => (hosts[1].id, e),
        (Err(e), Ok(_)) => (hosts[2].id, e),
        _ => panic!("expected one winner: {b:?} / {c:?}"),
    };
    assert!(matches!(loser, ClaimError::Busy(Some(_))), "{loser:?}");
    assert_eq!(headphone.holder(), Some(winner));
}

#[tokio::test(start_paused = true)]
async fn absent_members_do_not_delay_the_holder() {
    let (hosts, headphone, _) = group(2, &[id(7)]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);

    let s = switched(hosts[1].handle.claim(MAC).await);

    assert_eq!(s.from, Some(hosts[0].id));
    assert!(s.release < Duration::from_secs(5), "did not wait for the absent member: {s:?}");
}

#[tokio::test(start_paused = true)]
async fn claim_while_claiming_is_busy_here() {
    let (hosts, _, _) = group(2, &[]).await;
    hosts[1].acquire.store(HANG, Ordering::SeqCst);

    let (first, second) = tokio::join!(hosts[1].handle.claim(MAC), async {
        sleep(Duration::from_millis(10)).await;
        hosts[1].handle.claim(MAC).await
    });

    assert!(matches!(first, Err(ClaimError::Connect { .. })), "{first:?}");
    assert_eq!(second, Err(ClaimError::Busy(None)));
}

fn remote(command: rose_proto::Command) -> RemoteCommand {
    RemoteCommand::of(&command).expect("open to other members")
}

fn transparency() -> RemoteCommand {
    remote(rose_proto::Command::SetNoiseMode(rose_proto::NoiseMode::Transparency))
}

/// `pending` and the ANC level are what tell these snapshots apart.
fn session(anc_level: u8, pending: Vec<rose_proto::Capability>) -> SessionView {
    let model = rose_proto::models::by_key("EARFREE_I5", None).unwrap();
    let anc_level =
        Some(rose_session::Reported { value: anc_level, at: std::time::Instant::now() });
    let values = rose_session::Values { anc_level, ..Default::default() };
    let state =
        rose_session::DeviceState { model, phase: rose_session::Phase::Loaded, values, pending };
    SessionView::of(&state)
}

fn seen_session(view: &GroupView, mac: Mac) -> Option<SessionView> {
    view.headphones.iter().find(|h| h.mac == mac)?.session.clone()
}

#[test]
fn only_noise_effects_and_find_device_are_open_to_other_members() {
    use rose_proto::{Command, FindTarget};
    assert!(RemoteCommand::of(&Command::FindDevice(FindTarget::Stop)).is_some());
    assert!(RemoteCommand::of(&Command::SetEqPreset(4)).is_some());
    assert!(RemoteCommand::of(&Command::SetCustomEq(vec![0; 10])).is_none());
    assert!(RemoteCommand::of(&Command::SetMultipoint(true)).is_none());
    assert!(serde_json::from_str::<RemoteCommand>(r#"{"SetCustomEq":[0,0,0]}"#).is_err());
}

#[tokio::test(start_paused = true)]
async fn a_remote_command_runs_in_the_holders_session() {
    let (hosts, headphone, _) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[1], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    let executed = hosts[1].handle.command(MAC, transparency()).await.unwrap();

    assert_eq!(executed.outcome, Outcome::Confirmed);
    assert_eq!(executed.log.len(), 1);
    let ran = headphone.ran.lock().unwrap().clone();
    assert_eq!(ran, [(hosts[0].id, hosts[1].id, transparency().command())]);
}

#[tokio::test(start_paused = true)]
async fn a_remote_command_needs_a_holder_elsewhere() {
    let (hosts, _, _) = group(2, &[]).await;
    assert_eq!(hosts[1].handle.command(MAC, transparency()).await, Err(RemoteError::NoHolder));

    hosts[1].handle.publish(holding(MAC));
    assert_eq!(hosts[1].handle.command(MAC, transparency()).await, Err(RemoteError::Here));
}

#[tokio::test(start_paused = true)]
async fn a_holder_gone_offline_takes_no_remote_command() {
    let (hosts, headphone, world) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[1], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    world.cut(hosts[0].id);
    until(&hosts[1], |v| !online(v, hosts[0].id)).await;

    assert_eq!(hosts[1].handle.command(MAC, transparency()).await, Err(RemoteError::NoHolder));
    assert!(headphone.ran.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_holder_that_let_go_answers_not_holding() {
    let (hosts, _, _) = group(2, &[]).await;
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[1], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    let answer = hosts[1].handle.command(MAC, transparency()).await;

    assert_eq!(answer, Err(RemoteError::NotHolding(hosts[0].id)));
}

#[tokio::test(start_paused = true)]
async fn a_holder_in_a_handoff_answers_busy() {
    let (hosts, headphone, _) = group(3, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[1], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    let (_, answer) = tokio::join!(hosts[2].handle.claim(MAC), async {
        sleep(Duration::from_millis(100)).await;
        hosts[1].handle.command(MAC, transparency()).await
    });

    assert_eq!(answer, Err(RemoteError::Busy(hosts[0].id)));
    assert!(headphone.ran.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_remote_command_without_an_answer_times_out() {
    let (hosts, headphone, _) = group(2, &[]).await;
    *headphone.holder.lock().unwrap() = Some(hosts[0].id);
    headphone.hang_commands.store(true, Ordering::SeqCst);
    hosts[0].handle.publish(holding(MAC));
    until(&hosts[1], |v| holder(v, MAC) == Some(hosts[0].id)).await;

    let started = tokio::time::Instant::now();
    let answer = hosts[1].handle.command(MAC, transparency()).await;

    assert_eq!(answer, Err(RemoteError::Timeout(hosts[0].id)));
    assert_eq!(started.elapsed(), Config::default().command);
}

/// A member on a build without remote control: it syncs and says it holds
/// the headphone, and closes any conversation it cannot read.
fn start_outdated(world: &Arc<World>, me: PeerId, roster: Roster) {
    let (tx, mut incoming) = mpsc::channel::<(PeerId, Conversation)>(4);
    world.routes.lock().unwrap().insert(me, tx);
    let members = roster.known_peers().filter(|p| *p != me).collect();
    world.accepts.lock().unwrap().insert(me, members);
    let hello: Frame = serde_json::from_value(serde_json::json!({
        "Hello": { "roster": roster, "held": [{ "mac": MAC.to_string(), "session": null }] }
    }))
    .unwrap();
    tokio::spawn(async move {
        let mut kept = Vec::new();
        while let Some((_, mut conv)) = incoming.recv().await {
            let Some(first) = conv.rx.recv().await else { continue };
            if serde_json::to_string(&first).unwrap().contains("Hello") {
                conv.tx.send(hello.clone()).await.unwrap();
                kept.push(conv);
            }
        }
    });
}

#[tokio::test(start_paused = true)]
async fn a_holder_without_remote_control_shows_as_outdated() {
    let old = id(9);
    let (hosts, _, world) = group(1, &[old]).await;
    start_outdated(&world, old, roster(&[hosts[0].id, old]));
    hosts[0].handle.redial();
    until(&hosts[0], |v| holder(v, MAC) == Some(old)).await;

    let answer = hosts[0].handle.command(MAC, transparency()).await;

    assert_eq!(answer, Err(RemoteError::Outdated(old)));
}

#[tokio::test(start_paused = true)]
async fn session_snapshots_gather_but_writes_in_flight_go_out_at_once() {
    let (hosts, _, _) = group(2, &[]).await;
    let held = |s: SessionView| vec![Held { mac: MAC, session: Some(s) }];
    hosts[0].handle.publish(held(session(1, Vec::new())));
    until(&hosts[1], |v| seen_session(v, MAC) == Some(session(1, Vec::new()))).await;

    for level in 2..=4 {
        hosts[0].handle.publish(held(session(level, Vec::new())));
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(seen_session(&hosts[1].handle.view().borrow(), MAC), Some(session(1, Vec::new())));
    sleep(Config::default().coalesce).await;
    assert_eq!(seen_session(&hosts[1].handle.view().borrow(), MAC), Some(session(4, Vec::new())));

    let writing = session(4, vec![rose_proto::Capability::NoiseMode]);
    hosts[0].handle.publish(held(writing.clone()));
    sleep(Duration::from_millis(1)).await;
    assert_eq!(seen_session(&hosts[1].handle.view().borrow(), MAC), Some(writing));
}
