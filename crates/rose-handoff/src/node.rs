//! The node actor: one handoff at a time, as claimer or as holder.

use std::sync::Arc;
use std::time::Duration;

use log::{info, warn};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout};

use crate::{
    AudioLink, ClaimError, Claimed, Config, Conversation, Event, Msg, Network, PeerId, Switched,
};

enum Cmd {
    Claim { device: String, reply: oneshot::Sender<Result<Claimed, ClaimError>> },
    SetPeers(Vec<PeerId>),
}

/// Controls a running node. The node stops when every handle is dropped.
#[derive(Clone)]
pub struct Handle {
    cmd: mpsc::Sender<Cmd>,
    events: broadcast::Sender<Event>,
}

impl Handle {
    /// Moves `device`'s audio link to this host.
    pub async fn claim(&self, device: &str) -> Result<Claimed, ClaimError> {
        let (reply, answer) = oneshot::channel();
        let cmd = Cmd::Claim { device: device.to_owned(), reply };
        self.cmd.send(cmd).await.map_err(|_| ClaimError::Stopped)?;
        answer.await.map_err(|_| ClaimError::Stopped)?
    }

    /// Replaces the group's peers; a handoff already running keeps its own.
    pub async fn set_peers(&self, peers: Vec<PeerId>) {
        let _ = self.cmd.send(Cmd::SetPeers(peers)).await;
    }

    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }
}

struct Ctx<A, N> {
    audio: A,
    net: N,
    answer: Duration,
    release: Duration,
    acquire: Duration,
    restore: Duration,
    events: broadcast::Sender<Event>,
}

/// Starts a node on the current tokio runtime. `incoming` delivers
/// conversations that group members opened with this host.
pub fn start<A: AudioLink, N: Network>(
    audio: A,
    net: N,
    incoming: mpsc::Receiver<(PeerId, Conversation)>,
    config: Config,
) -> Handle {
    let (cmd, cmds) = mpsc::channel(8);
    let (events, _) = broadcast::channel(16);
    let ctx = Arc::new(Ctx {
        audio,
        net,
        answer: config.answer,
        release: config.release,
        acquire: config.acquire,
        restore: config.restore,
        events: events.clone(),
    });
    tokio::spawn(run(ctx, config.peers, cmds, incoming));
    Handle { cmd, events }
}

async fn run<A: AudioLink, N: Network>(
    ctx: Arc<Ctx<A, N>>,
    mut peers: Vec<PeerId>,
    mut cmds: mpsc::Receiver<Cmd>,
    mut incoming: mpsc::Receiver<(PeerId, Conversation)>,
) {
    let (done, mut finished) = mpsc::channel::<()>(1);
    let mut busy = false;
    let mut listening = true;
    loop {
        tokio::select! {
            Some(()) = finished.recv() => busy = false,
            cmd = cmds.recv() => match cmd {
                None => break,
                Some(Cmd::SetPeers(p)) => peers = p,
                Some(Cmd::Claim { reply, .. }) if busy => {
                    let _ = reply.send(Err(ClaimError::Busy(None)));
                }
                Some(Cmd::Claim { device, reply }) => {
                    busy = true;
                    let (ctx, peers, done) = (ctx.clone(), peers.clone(), done.clone());
                    tokio::spawn(async move {
                        let result = claim(&ctx, peers, &device).await;
                        if let Ok(Claimed::Switched(s)) = &result {
                            let _ = ctx.events.send(Event::In(s.clone()));
                        }
                        let _ = reply.send(result);
                        let _ = done.send(()).await;
                    });
                }
            },
            conv = incoming.recv(), if listening => match conv {
                None => listening = false,
                Some((peer, conv)) if busy => {
                    info!("claim from {peer}: busy with another handoff");
                    tokio::spawn(async move { let _ = conv.tx.send(Msg::Busy).await; });
                }
                Some((peer, conv)) => {
                    busy = true;
                    let (ctx, done) = (ctx.clone(), done.clone());
                    tokio::spawn(async move {
                        serve(&ctx, peer, conv).await;
                        let _ = done.send(()).await;
                    });
                }
            },
        }
    }
}

// ------------------------------------------------------------------ claimer

async fn claim<A: AudioLink, N: Network>(
    ctx: &Arc<Ctx<A, N>>,
    peers: Vec<PeerId>,
    device: &str,
) -> Result<Claimed, ClaimError> {
    if ctx.audio.holding(device).await.map_err(ClaimError::Audio)? {
        info!("claim {device}: already holding it");
        return Ok(Claimed::AlreadyHere);
    }
    let started = Instant::now();
    info!("claim {device}: asking {} peers", peers.len());
    let holder = match find_holder(ctx, peers, device).await? {
        None => {
            info!("claim {device}: no peer holds it");
            None
        }
        Some((peer, mut conv)) => {
            info!("claim {device}: {peer} releasing after {} ms", ms(started.elapsed()));
            match timeout(ctx.release, conv.rx.recv()).await {
                Ok(Some(Msg::Released)) => Some((peer, conv)),
                Ok(Some(Msg::Refused { reason })) => {
                    warn!("claim {device}: {peer} refused: {reason}");
                    return Err(ClaimError::Refused { peer, reason });
                }
                // Dropping the conversation makes the holder connect again.
                answer => {
                    warn!("claim {device}: {peer} did not release in time ({answer:?})");
                    let reason = "did not release in time".to_owned();
                    return Err(ClaimError::Refused { peer, reason });
                }
            }
        }
    };
    let release = started.elapsed();
    if let Some((peer, _)) = &holder {
        info!("claim {device}: {peer} released after {} ms", ms(release));
    }
    let connecting = Instant::now();
    let acquired = match timeout(ctx.acquire, ctx.audio.acquire(device)).await {
        Ok(r) => r,
        Err(_) => Err(format!("timed out after {:?}", ctx.acquire)),
    };
    let connect = connecting.elapsed();
    let from = holder.as_ref().map(|(p, _)| *p);
    match (acquired, holder) {
        (Ok(()), holder) => {
            info!("claim {device}: connected in {} ms", ms(connect));
            if let Some((_, conv)) = holder {
                let _ = conv.tx.send(Msg::Done).await;
            }
            Ok(Claimed::Switched(Switched { device: device.to_owned(), from, release, connect }))
        }
        (Err(reason), holder) => {
            warn!("claim {device}: connect failed after {} ms: {reason}", ms(connect));
            // A timed-out attempt may still be paging the headphone.
            let _ = timeout(ctx.release, ctx.audio.release(device)).await;
            let mut restored = None;
            if let Some((peer, mut conv)) = holder {
                let failed = Msg::Failed { reason: reason.clone() };
                if conv.tx.send(failed).await.is_ok()
                    && let Ok(Some(Msg::Restored { ok })) =
                        timeout(ctx.restore, conv.rx.recv()).await
                {
                    restored = Some(ok);
                }
                warn!("claim {device}: {peer} restored: {restored:?}");
            }
            Err(ClaimError::Connect { from, reason, restored })
        }
    }
}

fn ms(d: Duration) -> u128 {
    d.as_millis()
}

/// Asks every peer at once; returns the holder's conversation as soon as one
/// answers `Releasing`. Unreachable and silent peers are skipped.
async fn find_holder<A: AudioLink, N: Network>(
    ctx: &Arc<Ctx<A, N>>,
    peers: Vec<PeerId>,
    device: &str,
) -> Result<Option<(PeerId, Conversation)>, ClaimError> {
    let mut asks = JoinSet::new();
    for peer in peers {
        let (ctx, device) = (ctx.clone(), device.to_owned());
        asks.spawn(async move {
            let ask = async {
                let mut conv = ctx.net.open(peer).await.ok()?;
                conv.tx.send(Msg::Claim { device }).await.ok()?;
                let answer = conv.rx.recv().await?;
                Some((answer, conv))
            };
            (peer, timeout(ctx.answer, ask).await.ok().flatten())
        });
    }
    let mut busy = None;
    while let Some(joined) = asks.join_next().await {
        let Ok((peer, answer)) = joined else { continue };
        let Some((answer, conv)) = answer else {
            info!("claim {device}: {peer} unreachable or silent");
            continue;
        };
        match answer {
            Msg::Releasing => return Ok(Some((peer, conv))),
            Msg::Busy => {
                info!("claim {device}: {peer} busy");
                busy = Some(peer);
            }
            answer => info!("claim {device}: {peer} answered {answer:?}"),
        }
    }
    match busy {
        Some(peer) => Err(ClaimError::Busy(Some(peer))),
        None => Ok(None),
    }
}

// ------------------------------------------------------------------- holder

async fn serve<A: AudioLink, N: Network>(
    ctx: &Arc<Ctx<A, N>>,
    peer: PeerId,
    mut conv: Conversation,
) {
    let Ok(Some(Msg::Claim { device })) = timeout(ctx.answer, conv.rx.recv()).await else {
        return;
    };
    info!("claim from {peer} for {device}");
    match ctx.audio.holding(&device).await {
        Ok(true) => {}
        Ok(false) => {
            info!("claim from {peer}: not holding {device}");
            let _ = conv.tx.send(Msg::NotHolding).await;
            return;
        }
        Err(reason) => {
            warn!("claim from {peer}: cannot check {device}: {reason}");
            let _ = conv.tx.send(Msg::Refused { reason }).await;
            return;
        }
    }
    if conv.tx.send(Msg::Releasing).await.is_err() {
        warn!("claim from {peer}: gone before release");
        return;
    }
    let started = Instant::now();
    let released = match timeout(ctx.release, ctx.audio.release(&device)).await {
        Ok(r) => r,
        Err(_) => Err(format!("timed out after {:?}", ctx.release)),
    };
    if let Err(reason) = released {
        let ok = reconnect(ctx, &device).await;
        warn!("claim from {peer}: release of {device} failed: {reason}; reconnected: {ok}");
        let _ = conv.tx.send(Msg::Refused { reason }).await;
        return;
    }
    info!("claim from {peer}: released {device} in {} ms", ms(started.elapsed()));
    let answer = match conv.tx.send(Msg::Released).await {
        Ok(()) => timeout(ctx.acquire + ctx.answer, conv.rx.recv()).await.ok().flatten(),
        Err(_) => None,
    };
    if let Some(Msg::Done) = answer {
        info!("claim from {peer}: took {device}");
        let _ = ctx.events.send(Event::Out { device, to: peer });
        return;
    }
    // `Failed`, or the claimer went silent or away.
    warn!("claim from {peer}: answered {answer:?} after release; connecting {device} again");
    let ok = reconnect(ctx, &device).await;
    warn!("claim from {peer}: restored {device}: {ok}");
    let _ = conv.tx.send(Msg::Restored { ok }).await;
    let _ = ctx.events.send(Event::Restored { device, peer, ok });
}

async fn reconnect<A: AudioLink, N: Network>(ctx: &Arc<Ctx<A, N>>, device: &str) -> bool {
    matches!(timeout(ctx.acquire, ctx.audio.acquire(device)).await, Ok(Ok(())))
}
