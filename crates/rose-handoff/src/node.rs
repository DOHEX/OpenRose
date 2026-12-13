//! The node actor: the roster, a sync conversation per online member, and one
//! handoff at a time, as claimer or as holder.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use log::{info, warn};
use rose_session::Mac;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until, timeout};

use crate::roster::{Headphone, Member, Roster};
use crate::wire::{Frame, MacText, Msg};
use crate::{
    ClaimError, Claimed, Config, Conversation, Event, Executed, GroupView, HeadphoneView, Held,
    Host, MemberView, Network, PeerId, RemoteCommand, RemoteError, SessionView, Switched,
};

enum Cmd {
    Claim { mac: Mac, reply: oneshot::Sender<Result<Claimed, ClaimError>> },
    Command { mac: Mac, command: RemoteCommand, reply: oneshot::Sender<Remote> },
    Publish(Vec<Held>),
    AddMember { peer: PeerId, name: String },
    Remove(PeerId),
    Rename(String),
    AddHeadphone { mac: Mac, headphone: Headphone },
    ForgetHeadphone(Mac),
    Redial,
}

/// Controls a running node. The node stops when every handle is dropped.
#[derive(Clone)]
pub struct Handle {
    cmd: mpsc::UnboundedSender<Cmd>,
    view: watch::Receiver<GroupView>,
    roster: watch::Receiver<Roster>,
    events: broadcast::Sender<Event>,
}

impl Handle {
    /// Moves the audio link of the headphone at `mac` to this host.
    pub async fn claim(&self, mac: Mac) -> Result<Claimed, ClaimError> {
        let (reply, answer) = oneshot::channel();
        self.cmd.send(Cmd::Claim { mac, reply }).map_err(|_| ClaimError::Stopped)?;
        answer.await.map_err(|_| ClaimError::Stopped)?
    }

    /// Has the holder of the headphone at `mac` run `command` in its session.
    pub async fn command(&self, mac: Mac, command: RemoteCommand) -> Remote {
        let (reply, answer) = oneshot::channel();
        self.cmd.send(Cmd::Command { mac, command, reply }).map_err(|_| RemoteError::Stopped)?;
        answer.await.map_err(|_| RemoteError::Stopped)?
    }

    /// The group: members and whether they are online, headphones and who
    /// holds them.
    pub fn view(&self) -> watch::Receiver<GroupView> {
        self.view.clone()
    }

    /// The roster, to save: it changes on every write here or elsewhere.
    pub fn roster(&self) -> watch::Receiver<Roster> {
        self.roster.clone()
    }

    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// What this host holds now; call it whenever its audio links or
    /// sessions change.
    pub fn publish(&self, held: Vec<Held>) {
        let _ = self.cmd.send(Cmd::Publish(held));
    }

    /// Adds a host that just paired with this one.
    pub fn add_member(&self, peer: PeerId, name: String) {
        let _ = self.cmd.send(Cmd::AddMember { peer, name });
    }

    /// Removes `peer` from the group, everywhere. Removing this host leaves
    /// the group: the roster is cleared.
    pub fn remove(&self, peer: PeerId) {
        let _ = self.cmd.send(Cmd::Remove(peer));
    }

    pub fn rename(&self, name: String) {
        let _ = self.cmd.send(Cmd::Rename(name));
    }

    /// Records a headphone this host connected, so every member can claim it.
    pub fn add_headphone(&self, mac: Mac, headphone: Headphone) {
        let _ = self.cmd.send(Cmd::AddHeadphone { mac, headphone });
    }

    pub fn forget_headphone(&self, mac: Mac) {
        let _ = self.cmd.send(Cmd::ForgetHeadphone(mac));
    }

    /// Dials every offline member now, e.g. after the network changed.
    pub fn redial(&self) {
        let _ = self.cmd.send(Cmd::Redial);
    }
}

type Remote = Result<Executed, RemoteError>;

/// What claim and holder tasks need.
struct Ctx<H, N> {
    host: H,
    net: N,
    config: Config,
    events: broadcast::Sender<Event>,
}

/// Starts a node on the current tokio runtime as `me`, named `name`, with the
/// saved `roster`. `incoming` delivers conversations that members opened
/// with this host.
pub fn start<H: Host, N: Network>(
    host: H,
    net: N,
    incoming: mpsc::Receiver<(PeerId, Conversation)>,
    me: PeerId,
    name: String,
    roster: Roster,
    config: Config,
) -> Handle {
    let (cmd, cmds) = mpsc::unbounded_channel();
    let (events, _) = broadcast::channel(16);
    let (internal, internals) = mpsc::unbounded_channel();
    let mut node = Node {
        ctx: Arc::new(Ctx { host, net, config, events: events.clone() }),
        me,
        name,
        roster,
        held: Vec::new(),
        sent: Vec::new(),
        flush_at: None,
        links: HashMap::new(),
        dialing: HashSet::new(),
        next_link: 0,
        busy: false,
        internal,
        view: watch::channel(GroupView { me, members: Vec::new(), headphones: Vec::new() }).0,
        saved: watch::channel(Roster::default()).0,
    };
    node.write_own_name();
    node.roster_changed();
    let handle =
        Handle { cmd, view: node.view.subscribe(), roster: node.saved.subscribe(), events };
    tokio::spawn(node.run(cmds, incoming, internals));
    handle
}

/// What tasks the node spawned report back.
enum Internal {
    Dialed {
        peer: PeerId,
        conv: Option<Conversation>,
    },
    /// A conversation a member opened, with its first message.
    Incoming {
        peer: PeerId,
        first: Msg,
        conv: Conversation,
    },
    Frame {
        peer: PeerId,
        link: u64,
        msg: Msg,
    },
    Closed {
        peer: PeerId,
        link: u64,
    },
    HandoffDone,
}

/// A live sync conversation with a member.
struct Link {
    id: u64,
    /// Who opened the conversation: of two between the same pair, both keep
    /// the one the smaller peer opened.
    opener: PeerId,
    tx: mpsc::UnboundedSender<Msg>,
    held: Vec<Held>,
}

struct Node<H, N> {
    ctx: Arc<Ctx<H, N>>,
    me: PeerId,
    name: String,
    roster: Roster,
    held: Vec<Held>,
    /// The held headphones members were last sent.
    sent: Vec<Held>,
    /// When `held` goes out, while it differs from `sent`.
    flush_at: Option<Instant>,
    links: HashMap<PeerId, Link>,
    dialing: HashSet<PeerId>,
    next_link: u64,
    busy: bool,
    internal: mpsc::UnboundedSender<Internal>,
    view: watch::Sender<GroupView>,
    saved: watch::Sender<Roster>,
}

impl<H: Host, N: Network> Node<H, N> {
    async fn run(
        mut self,
        mut cmds: mpsc::UnboundedReceiver<Cmd>,
        mut incoming: mpsc::Receiver<(PeerId, Conversation)>,
        mut internals: mpsc::UnboundedReceiver<Internal>,
    ) {
        let mut redial = interval(self.ctx.config.redial);
        redial.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut listening = true;
        loop {
            tokio::select! {
                cmd = cmds.recv() => match cmd {
                    None => break,
                    Some(cmd) => self.on_cmd(cmd),
                },
                Some(internal) = internals.recv() => self.on_internal(internal),
                conv = incoming.recv(), if listening => match conv {
                    None => listening = false,
                    Some((peer, conv)) => self.first_message(peer, conv),
                },
                _ = redial.tick() => self.dial_offline(),
                () = sleep_until(self.flush_at.unwrap_or_else(Instant::now)),
                    if self.flush_at.is_some() => self.flush_held(),
            }
        }
    }

    fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Claim { reply, .. } if self.busy => {
                let _ = reply.send(Err(ClaimError::Busy(None)));
            }
            Cmd::Claim { mac, reply } => self.claim(mac, reply),
            Cmd::Command { mac, command, reply } => self.command(mac, command, reply),
            Cmd::Publish(held) => {
                if held != self.held {
                    self.held = held;
                    self.publish_view();
                    if urgent(&self.sent, &self.held) {
                        self.flush_held();
                    } else if self.flush_at.is_none() {
                        self.flush_at = Some(Instant::now() + self.ctx.config.coalesce);
                    }
                }
            }
            Cmd::AddMember { peer, name } => {
                if self.roster.set_member(self.me, peer, Member { name }) {
                    self.roster_changed();
                }
            }
            Cmd::Remove(peer) => {
                if self.roster.remove_member(self.me, peer) {
                    self.roster_changed();
                }
            }
            Cmd::Rename(name) => {
                self.name = name;
                self.write_own_name();
                self.roster_changed();
            }
            Cmd::AddHeadphone { mac, headphone } => {
                if self.roster.set_headphone(self.me, mac, headphone) {
                    self.roster_changed();
                }
            }
            Cmd::ForgetHeadphone(mac) => {
                if self.roster.forget_headphone(self.me, mac) {
                    self.roster_changed();
                }
            }
            Cmd::Redial => self.dial_offline(),
        }
    }

    fn on_internal(&mut self, internal: Internal) {
        match internal {
            Internal::Dialed { peer, conv } => {
                self.dialing.remove(&peer);
                match conv {
                    Some(conv) if self.roster.member(peer).is_some() => {
                        if self.add_link(peer, self.me, conv) {
                            self.send(peer, self.hello());
                            self.publish_view();
                        }
                    }
                    Some(_) => {}
                    None => info!("sync {peer}: unreachable"),
                }
            }
            Internal::Incoming { peer, first, conv } => self.incoming(peer, first, conv),
            Internal::Frame { peer, link, msg } => {
                if self.links.get(&peer).is_some_and(|l| l.id == link) {
                    self.on_frame(peer, msg);
                }
            }
            Internal::Closed { peer, link } => {
                if self.links.get(&peer).is_some_and(|l| l.id == link) {
                    info!("sync {peer}: closed");
                    self.links.remove(&peer);
                    self.publish_view();
                    self.dial_offline();
                }
            }
            Internal::HandoffDone => self.busy = false,
        }
    }

    fn write_own_name(&mut self) {
        let member = Member { name: self.name.clone() };
        self.roster.set_member(self.me, self.me, member);
    }

    /// After any change to the roster: tell every member, drop removed ones,
    /// reach new ones, and save.
    fn roster_changed(&mut self) {
        if self.roster.is_removed(self.me) {
            info!("removed from the group");
            self.links.clear();
            self.roster = Roster::default();
            self.write_own_name();
        }
        self.broadcast(|| Msg::Roster(self.roster.clone()));
        let roster = &self.roster;
        self.links.retain(|peer, _| roster.member(*peer).is_some());
        let known = self.roster.known_peers().filter(|p| *p != self.me).collect();
        self.ctx.net.set_members(known);
        self.dial_offline();
        self.saved.send_replace(self.roster.clone());
        self.publish_view();
    }

    fn merge(&mut self, roster: &Roster) {
        if self.roster.merge(roster) {
            self.roster_changed();
        }
    }

    fn hello(&self) -> Msg {
        Msg::Hello { roster: self.roster.clone(), held: self.held.clone() }
    }

    /// Dials every member without a sync conversation and not being dialled.
    fn dial_offline(&mut self) {
        let offline: Vec<PeerId> = self
            .roster
            .members()
            .map(|(peer, _)| peer)
            .filter(|p| *p != self.me && !self.links.contains_key(p) && !self.dialing.contains(p))
            .collect();
        for peer in offline {
            self.dialing.insert(peer);
            let (ctx, internal) = (self.ctx.clone(), self.internal.clone());
            tokio::spawn(async move {
                let conv = timeout(ctx.config.answer, ctx.net.open(peer)).await;
                let conv = match conv {
                    Ok(Ok(conv)) => Some(conv),
                    _ => None,
                };
                let _ = internal.send(Internal::Dialed { peer, conv });
            });
        }
    }

    /// Takes `conv` as the sync conversation with `peer`, unless the one
    /// already there wins (see [`Link::opener`]). Returns whether it did.
    fn add_link(&mut self, peer: PeerId, opener: PeerId, conv: Conversation) -> bool {
        if let Some(existing) = self.links.get(&peer)
            && existing.opener != opener
            && existing.opener == self.me.min(peer)
        {
            return false;
        }
        let id = self.next_link;
        self.next_link += 1;
        let (tx, mut outbox) = mpsc::unbounded_channel::<Msg>();
        let Conversation { tx: conv_tx, rx: mut conv_rx } = conv;
        tokio::spawn(async move {
            while let Some(msg) = outbox.recv().await {
                if conv_tx.send(Frame(msg)).await.is_err() {
                    break;
                }
            }
        });
        let internal = self.internal.clone();
        tokio::spawn(async move {
            while let Some(Frame(msg)) = conv_rx.recv().await {
                if internal.send(Internal::Frame { peer, link: id, msg }).is_err() {
                    return;
                }
            }
            let _ = internal.send(Internal::Closed { peer, link: id });
        });
        info!("sync {peer}: up");
        self.links.insert(peer, Link { id, opener, tx, held: Vec::new() });
        true
    }

    fn send(&self, peer: PeerId, msg: Msg) {
        if let Some(link) = self.links.get(&peer) {
            let _ = link.tx.send(msg);
        }
    }

    fn broadcast(&self, msg: impl Fn() -> Msg) {
        for link in self.links.values() {
            let _ = link.tx.send(msg());
        }
    }

    /// Reads the first message of a conversation a member opened, which says
    /// what it is.
    fn first_message(&self, peer: PeerId, mut conv: Conversation) {
        let (answer, internal) = (self.ctx.config.answer, self.internal.clone());
        tokio::spawn(async move {
            if let Ok(Some(Frame(first))) = timeout(answer, conv.rx.recv()).await {
                let _ = internal.send(Internal::Incoming { peer, first, conv });
            }
        });
    }

    fn incoming(&mut self, peer: PeerId, first: Msg, conv: Conversation) {
        let member = self.roster.member(peer).is_some();
        match first {
            Msg::Hello { roster, held } if member => {
                if self.add_link(peer, peer, conv) {
                    self.send(peer, self.hello());
                    if let Some(link) = self.links.get_mut(&peer) {
                        link.held = held;
                    }
                    self.publish_view();
                }
                self.merge(&roster);
            }
            Msg::Hello { .. } => {
                info!("sync {peer}: removed from the group, telling it");
                let msg = Frame(Msg::Roster(self.roster.clone()));
                tokio::spawn(async move {
                    let _ = conv.tx.send(msg).await;
                });
            }
            Msg::Claim { mac } if member => self.serve(peer, mac.0, conv),
            Msg::Command { mac, command } if member => self.execute(peer, mac.0, command, conv),
            other => info!("{peer} opened with {other:?}; ignored"),
        }
    }

    fn on_frame(&mut self, peer: PeerId, msg: Msg) {
        match msg {
            Msg::Hello { roster, held } => {
                if let Some(link) = self.links.get_mut(&peer) {
                    link.held = held;
                }
                self.publish_view();
                self.merge(&roster);
            }
            Msg::Roster(roster) => self.merge(&roster),
            Msg::Held(held) => {
                if let Some(link) = self.links.get_mut(&peer) {
                    link.held = held;
                }
                self.publish_view();
            }
            other => info!("sync {peer}: unexpected {other:?}"),
        }
    }

    /// The member holding `mac` by what it says: this host first.
    fn holder(&self, mac: Mac) -> Option<(PeerId, &Held)> {
        let mine = self.held.iter().find(|h| h.mac == mac).map(|h| (self.me, h));
        mine.or_else(|| {
            let mut peers: Vec<_> = self.links.iter().collect();
            peers.sort_by_key(|(p, _)| **p);
            peers
                .into_iter()
                .find_map(|(p, l)| l.held.iter().find(|h| h.mac == mac).map(|h| (*p, h)))
        })
    }

    fn publish_view(&self) {
        let members = self
            .roster
            .members()
            .map(|(peer, m)| MemberView {
                peer,
                name: m.name.clone(),
                online: peer == self.me || self.links.contains_key(&peer),
            })
            .collect();
        let headphones = self
            .roster
            .headphones()
            .map(|(mac, headphone)| {
                let holder = self.holder(mac);
                HeadphoneView {
                    mac,
                    headphone: headphone.clone(),
                    holder: holder.map(|(p, _)| p),
                    session: holder.and_then(|(_, h)| h.session.clone()),
                }
            })
            .collect();
        self.view.send_if_modified(|view| {
            let new = GroupView { me: self.me, members, headphones };
            let changed = *view != new;
            *view = new;
            changed
        });
    }

    fn claim(&mut self, mac: Mac, reply: oneshot::Sender<Result<Claimed, ClaimError>>) {
        self.busy = true;
        let mut online: Vec<_> = self.links.keys().copied().collect();
        online.sort();
        let asks = match self.holder(mac) {
            Some((peer, _)) if peer != self.me => {
                online.retain(|p| *p != peer);
                vec![vec![peer], online]
            }
            _ => vec![online],
        };
        let (ctx, internal) = (self.ctx.clone(), self.internal.clone());
        tokio::spawn(async move {
            let result = claim(&ctx, asks, mac).await;
            if let Ok(Claimed::Switched(s)) = &result {
                let _ = ctx.events.send(Event::In(s.clone()));
            }
            let _ = reply.send(result);
            let _ = internal.send(Internal::HandoffDone);
        });
    }

    fn serve(&mut self, peer: PeerId, mac: Mac, conv: Conversation) {
        if self.busy {
            info!("claim from {peer}: busy with another handoff");
            tokio::spawn(async move {
                let _ = conv.tx.send(Frame(Msg::Busy)).await;
            });
            return;
        }
        self.busy = true;
        let (ctx, internal) = (self.ctx.clone(), self.internal.clone());
        tokio::spawn(async move {
            serve(&ctx, peer, mac, conv).await;
            let _ = internal.send(Internal::HandoffDone);
        });
    }

    /// Sends what this host holds now, when members have not had it yet.
    fn flush_held(&mut self) {
        self.flush_at = None;
        if self.sent != self.held {
            self.sent = self.held.clone();
            self.broadcast(|| Msg::Held(self.held.clone()));
        }
    }

    fn command(&self, mac: Mac, command: RemoteCommand, reply: oneshot::Sender<Remote>) {
        let peer = match self.holder(mac) {
            Some((peer, _)) if peer == self.me => {
                let _ = reply.send(Err(RemoteError::Here));
                return;
            }
            Some((peer, _)) => peer,
            None => {
                let _ = reply.send(Err(RemoteError::NoHolder));
                return;
            }
        };
        let ctx = self.ctx.clone();
        tokio::spawn(async move {
            let _ = reply.send(ask(&ctx, peer, mac, command).await);
        });
    }

    /// Runs a member's command in this host's session. A handoff here answers
    /// `Busy`: the session is about to end or to start.
    fn execute(&self, peer: PeerId, mac: Mac, command: RemoteCommand, conv: Conversation) {
        let busy = self.busy;
        let ctx = self.ctx.clone();
        tokio::spawn(async move {
            let answer = if busy {
                info!("command from {peer} for {mac}: busy with a handoff");
                Msg::Busy
            } else {
                info!("command from {peer} for {mac}: {command:?}");
                match ctx.host.execute(peer, mac, command).await {
                    Some(executed) => {
                        info!("command from {peer} for {mac}: {:?}", executed.outcome);
                        Msg::Applied(executed)
                    }
                    None => {
                        info!("command from {peer}: no session of {mac} here");
                        Msg::NotHolding
                    }
                }
            };
            send(&conv, answer).await;
        });
    }
}

/// Whether held headphones go out without gathering: a headphone came or
/// went, a session started or ended, or a write began or ended.
fn urgent(sent: &[Held], held: &[Held]) -> bool {
    sent.len() != held.len()
        || sent.iter().zip(held).any(|(a, b)| {
            a.mac != b.mac
                || a.session.as_ref().map(SessionView::pending)
                    != b.session.as_ref().map(SessionView::pending)
        })
}

/// Asks `peer`, the holder, to run `command` on `mac`.
async fn ask<H: Host, N: Network>(
    ctx: &Arc<Ctx<H, N>>,
    peer: PeerId,
    mac: Mac,
    command: RemoteCommand,
) -> Remote {
    let ask = async {
        let mut conv = ctx.net.open(peer).await.map_err(|_| RemoteError::Unreachable(peer))?;
        if !send(&conv, Msg::Command { mac: MacText(mac), command }).await {
            return Err(RemoteError::Unreachable(peer));
        }
        match recv(&mut conv).await {
            Some(Msg::Applied(executed)) => Ok(executed),
            Some(Msg::NotHolding) => Err(RemoteError::NotHolding(peer)),
            Some(Msg::Busy) => Err(RemoteError::Busy(peer)),
            Some(other) => {
                warn!("command to {peer}: unexpected {other:?}");
                Err(RemoteError::Outdated(peer))
            }
            None => Err(RemoteError::Outdated(peer)),
        }
    };
    let answer = timeout(ctx.config.command, ask).await;
    let answer = answer.unwrap_or(Err(RemoteError::Timeout(peer)));
    if let Err(e) = &answer {
        warn!("command to {peer} for {mac}: {e}");
    }
    answer
}

fn ms(d: Duration) -> u128 {
    d.as_millis()
}

async fn recv(conv: &mut Conversation) -> Option<Msg> {
    conv.rx.recv().await.map(|Frame(m)| m)
}

async fn send(conv: &Conversation, msg: Msg) -> bool {
    conv.tx.send(Frame(msg)).await.is_ok()
}

/// Asks each round of members in turn until one holds the headphone, then
/// moves it here.
async fn claim<H: Host, N: Network>(
    ctx: &Arc<Ctx<H, N>>,
    asks: Vec<Vec<PeerId>>,
    mac: Mac,
) -> Result<Claimed, ClaimError> {
    let c = &ctx.config;
    if ctx.host.holding(mac).await.map_err(ClaimError::Audio)? {
        info!("claim {mac}: already holding it");
        return Ok(Claimed::AlreadyHere);
    }
    let started = Instant::now();
    let mut found = None;
    for targets in asks.into_iter().filter(|t| !t.is_empty()) {
        info!("claim {mac}: asking {targets:?}");
        found = find_holder(ctx, targets, mac).await?;
        if found.is_some() {
            break;
        }
    }
    let holder = match found {
        None => {
            info!("claim {mac}: no member holds it");
            None
        }
        Some((peer, mut conv)) => {
            info!("claim {mac}: {peer} releasing after {} ms", ms(started.elapsed()));
            match timeout(c.release, recv(&mut conv)).await {
                Ok(Some(Msg::Released)) => Some((peer, conv)),
                Ok(Some(Msg::Refused { reason })) => {
                    warn!("claim {mac}: {peer} refused: {reason}");
                    return Err(ClaimError::Refused { peer, reason });
                }
                answer => {
                    warn!("claim {mac}: {peer} did not release in time ({answer:?})");
                    let reason = "did not release in time".to_owned();
                    return Err(ClaimError::Refused { peer, reason });
                }
            }
        }
    };
    let release = started.elapsed();
    if let Some((peer, _)) = &holder {
        info!("claim {mac}: {peer} released after {} ms", ms(release));
    }
    let connecting = Instant::now();
    let acquired = match timeout(c.acquire, ctx.host.acquire(mac)).await {
        Ok(r) => r,
        Err(_) => Err(format!("timed out after {:?}", c.acquire)),
    };
    let connect = connecting.elapsed();
    let from = holder.as_ref().map(|(p, _)| *p);
    match (acquired, holder) {
        (Ok(()), holder) => {
            info!("claim {mac}: connected in {} ms", ms(connect));
            if let Some((_, conv)) = holder {
                send(&conv, Msg::Done).await;
            }
            Ok(Claimed::Switched(Switched { mac, from, release, connect }))
        }
        (Err(reason), holder) => {
            warn!("claim {mac}: connect failed after {} ms: {reason}", ms(connect));
            let _ = timeout(c.release, ctx.host.release(mac)).await;
            let mut restored = None;
            if let Some((peer, mut conv)) = holder {
                let failed = Msg::Failed { reason: reason.clone() };
                if send(&conv, failed).await
                    && let Ok(Some(Msg::Restored { ok })) =
                        timeout(c.restore, recv(&mut conv)).await
                {
                    restored = Some(ok);
                }
                warn!("claim {mac}: {peer} restored: {restored:?}");
            }
            Err(ClaimError::Connect { from, reason, restored })
        }
    }
}

/// Asks `targets` at once; returns the holder's conversation as soon as one
/// answers `Releasing`. Unreachable and silent members are skipped.
async fn find_holder<H: Host, N: Network>(
    ctx: &Arc<Ctx<H, N>>,
    targets: Vec<PeerId>,
    mac: Mac,
) -> Result<Option<(PeerId, Conversation)>, ClaimError> {
    let mut asks = JoinSet::new();
    for peer in targets {
        let ctx = ctx.clone();
        asks.spawn(async move {
            let ask = async {
                let mut conv = ctx.net.open(peer).await.ok()?;
                send(&conv, Msg::Claim { mac: MacText(mac) }).await.then_some(())?;
                let answer = recv(&mut conv).await?;
                Some((answer, conv))
            };
            (peer, timeout(ctx.config.answer, ask).await.ok().flatten())
        });
    }
    let mut busy = None;
    while let Some(joined) = asks.join_next().await {
        let Ok((peer, answer)) = joined else { continue };
        let Some((answer, conv)) = answer else {
            info!("claim {mac}: {peer} unreachable or silent");
            continue;
        };
        match answer {
            Msg::Releasing => return Ok(Some((peer, conv))),
            Msg::Busy => {
                info!("claim {mac}: {peer} busy");
                busy = Some(peer);
            }
            answer => info!("claim {mac}: {peer} answered {answer:?}"),
        }
    }
    match busy {
        Some(peer) => Err(ClaimError::Busy(Some(peer))),
        None => Ok(None),
    }
}

async fn serve<H: Host, N: Network>(
    ctx: &Arc<Ctx<H, N>>,
    peer: PeerId,
    mac: Mac,
    mut conv: Conversation,
) {
    let c = &ctx.config;
    info!("claim from {peer} for {mac}");
    match ctx.host.holding(mac).await {
        Ok(true) => {}
        Ok(false) => {
            info!("claim from {peer}: not holding {mac}");
            send(&conv, Msg::NotHolding).await;
            return;
        }
        Err(reason) => {
            warn!("claim from {peer}: cannot check {mac}: {reason}");
            send(&conv, Msg::Refused { reason }).await;
            return;
        }
    }
    if !send(&conv, Msg::Releasing).await {
        warn!("claim from {peer}: gone before release");
        return;
    }
    let started = Instant::now();
    let released = match timeout(c.release, ctx.host.release(mac)).await {
        Ok(r) => r,
        Err(_) => Err(format!("timed out after {:?}", c.release)),
    };
    if let Err(reason) = released {
        let ok = reconnect(ctx, mac).await;
        warn!("claim from {peer}: release of {mac} failed: {reason}; reconnected: {ok}");
        send(&conv, Msg::Refused { reason }).await;
        return;
    }
    info!("claim from {peer}: released {mac} in {} ms", ms(started.elapsed()));
    let answer = match send(&conv, Msg::Released).await {
        true => timeout(c.acquire + c.release + c.answer, recv(&mut conv)).await.ok().flatten(),
        false => None,
    };
    if let Some(Msg::Done) = answer {
        info!("claim from {peer}: took {mac}");
        let _ = ctx.events.send(Event::Out { mac, to: peer });
        return;
    }
    warn!("claim from {peer}: answered {answer:?} after release; connecting {mac} again");
    let ok = reconnect(ctx, mac).await;
    warn!("claim from {peer}: restored {mac}: {ok}");
    send(&conv, Msg::Restored { ok }).await;
    let _ = ctx.events.send(Event::Restored { mac, peer, ok });
}

async fn reconnect<H: Host, N: Network>(ctx: &Arc<Ctx<H, N>>, mac: Mac) -> bool {
    matches!(timeout(ctx.config.acquire, ctx.host.acquire(mac)).await, Ok(Ok(())))
}
