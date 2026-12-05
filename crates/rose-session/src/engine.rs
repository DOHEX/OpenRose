//! The session task: one task owns the codec, the link's writer and its
//! notification stream, the write queue and every timer, so none of it needs
//! locking.
//!
//! Loop shape: write the queue head when its pacing deadline has passed
//! (notifications and requests keep being served while the write is in
//! flight), otherwise sleep until the nearest deadline (next write, re-query
//! round, write-confirmation window) or the next notification / request.

mod apply;
mod clock;

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use rose_proto::{Capability, Codec, Command, Event, Frame, ModelSpec, codec_for};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};

use crate::link::{FrameWriter, Link, TransportError};
use crate::state::{DeviceState, LogEntry, Phase, Values, WriteOutcome};
use crate::{CommandError, Request, SessionHandle};

use apply::{apply_event, capability_of, compare, has_readback, has_value, threshold_value};

/// V2 rule, applied to every family: missing capabilities are asked again
/// this often, at most [`MAX_ROUNDS`] times.
const REQUERY_INTERVAL: Duration = Duration::from_millis(1800);
const MAX_ROUNDS: u8 = 4;
/// How long a written command waits for a report, and again after its
/// confirmation re-query.
const CONFIRM_WAIT: Duration = Duration::from_secs(1);
const LOG_CAPACITY: usize = 512;
const REQUEST_QUEUE: usize = 64;

type CommandReply = oneshot::Sender<Result<WriteOutcome, CommandError>>;
type RefreshReply = oneshot::Sender<Result<(), CommandError>>;

/// Why a frame is in the queue; decides what its write result means.
#[derive(Debug, Clone, Copy)]
enum Tag {
    /// Part of the handshake; the re-query timer starts after the last one.
    Handshake,
    /// Re-query round or time sync: nobody waits for it.
    Internal,
    /// A frame of a `send`; reports count once the `last` frame is on the wire.
    Command {
        id: u64,
        last: bool,
    },
    Refresh {
        id: u64,
        last: bool,
    },
    /// The single re-query that follows a silent write.
    ConfirmQuery {
        id: u64,
        last: bool,
    },
}

impl Tag {
    fn request_id(self) -> Option<u64> {
        match self {
            Self::Handshake | Self::Internal => None,
            Self::Command { id, .. } | Self::Refresh { id, .. } | Self::ConfirmQuery { id, .. } => {
                Some(id)
            }
        }
    }
}

struct Job {
    frame: Frame,
    /// Waited after the previous write completes, on top of the write gap.
    delay_ms: u32,
    tag: Tag,
}

enum Stage {
    /// Frames are queued or being written.
    Queued,
    /// Written; waiting for a report until `deadline`.
    Written { deadline: Instant, requeried: bool },
    /// The confirmation query is queued, not yet written.
    Requerying,
}

struct Pending {
    id: u64,
    command: Command,
    capability: Capability,
    reply: CommandReply,
    stage: Stage,
    /// The last frame has started its write: reports now answer this command.
    armed: bool,
    /// A report of the targeted field differed from the requested value.
    mismatch: bool,
}

enum Flow {
    Continue,
    End,
}

fn std_now() -> std::time::Instant {
    Instant::now().into_std()
}

async fn sleep_until_opt(deadline: Option<Instant>) {
    match deadline {
        Some(t) => sleep_until(t).await,
        None => std::future::pending().await,
    }
}

pub(crate) fn spawn(
    model: &'static ModelSpec,
    link: Link,
) -> (SessionHandle, broadcast::Receiver<LogEntry>) {
    let (requests_tx, requests_rx) = mpsc::channel(REQUEST_QUEUE);
    let (state_tx, state_rx) = watch::channel(DeviceState {
        model,
        phase: Phase::Handshaking,
        values: Values::default(),
        pending: Vec::new(),
    });
    let (log_tx, log_rx) = broadcast::channel(LOG_CAPACITY);
    let engine = Engine::new(model, state_tx, log_tx, requests_rx);
    tokio::spawn(engine.run(link));
    (SessionHandle { requests: requests_tx, state: state_rx }, log_rx)
}

struct Engine {
    model: &'static ModelSpec,
    codec: Box<dyn Codec>,
    gap: Duration,
    state: watch::Sender<DeviceState>,
    log: broadcast::Sender<LogEntry>,
    requests: mpsc::Receiver<Request>,
    queue: VecDeque<Job>,
    started: Instant,
    last_write_done: Option<Instant>,
    /// Capabilities the device can be asked for and reports a value of.
    readable: Vec<Capability>,
    handshake_left: usize,
    rounds: u8,
    next_round: Option<Instant>,
    pending: Vec<Pending>,
    refreshes: HashMap<u64, RefreshReply>,
    next_id: u64,
}

impl Engine {
    fn new(
        model: &'static ModelSpec,
        state: watch::Sender<DeviceState>,
        log: broadcast::Sender<LogEntry>,
        requests: mpsc::Receiver<Request>,
    ) -> Self {
        let codec = codec_for(model);
        Self {
            model,
            gap: Duration::from_millis(u64::from(codec.transport().write_gap_ms)),
            codec,
            state,
            log,
            requests,
            queue: VecDeque::new(),
            started: Instant::now(),
            last_write_done: None,
            readable: readable_capabilities(model),
            handshake_left: 0,
            rounds: 0,
            next_round: None,
            pending: Vec::new(),
            refreshes: HashMap::new(),
            next_id: 0,
        }
    }

    async fn run(mut self, link: Link) {
        let Link { mut writer, mut notifications } = link;
        self.enqueue_handshake();
        loop {
            if self.front_ready_at().is_some_and(|t| t <= Instant::now()) {
                match self.write_next(&mut *writer, &mut notifications).await {
                    Flow::Continue => continue,
                    Flow::End => break,
                }
            }
            let deadline = self.next_deadline();
            tokio::select! {
                biased;
                chunk = notifications.recv() => match chunk {
                    Some(chunk) => self.on_chunk(&chunk),
                    None => break,
                },
                request = self.requests.recv() => match request {
                    Some(Request::Send(command, reply)) => self.on_send(command, reply),
                    Some(Request::Refresh(capabilities, reply)) => self.on_refresh(&capabilities, reply),
                    Some(Request::Close) | None => break,
                },
                () = sleep_until_opt(deadline) => self.on_timer(),
            }
        }
        self.shut_down();
    }

    // ------------------------------------------------------------ writing

    fn enqueue_handshake(&mut self) {
        for step in self.codec.init_sequence() {
            self.queue.push_back(Job {
                frame: step.frame,
                delay_ms: step.delay_ms,
                tag: Tag::Handshake,
            });
            self.handshake_left += 1;
        }
        if self.handshake_left == 0 {
            self.next_round = Some(Instant::now() + REQUERY_INTERVAL);
        }
        // Models that need the host clock get it right after the handshake.
        if self.model.has(Capability::TimeSync)
            && let Ok(frames) = self.codec.encode(&Command::SyncTime(clock::local_now()))
        {
            for frame in frames {
                self.queue.push_back(Job { frame, delay_ms: 0, tag: Tag::Internal });
            }
        }
    }

    fn enqueue_frames(&mut self, frames: Vec<Frame>, tag: impl Fn(bool) -> Tag) {
        let n = frames.len();
        for (i, frame) in frames.into_iter().enumerate() {
            self.queue.push_back(Job { frame, delay_ms: 0, tag: tag(i + 1 == n) });
        }
    }

    fn front_ready_at(&self) -> Option<Instant> {
        let job = self.queue.front()?;
        let delay = Duration::from_millis(u64::from(job.delay_ms));
        Some(match self.last_write_done {
            Some(done) => done + self.gap + delay,
            None => self.started + delay,
        })
    }

    async fn write_next(
        &mut self,
        writer: &mut dyn FrameWriter,
        notifications: &mut mpsc::Receiver<Vec<u8>>,
    ) -> Flow {
        let Some(job) = self.queue.pop_front() else { return Flow::Continue };
        self.log(LogEntry::Tx { at: std_now(), frame: job.frame.clone() });
        if let Tag::Command { id, last: true } = job.tag
            && let Some(p) = self.pending.iter_mut().find(|p| p.id == id)
        {
            p.armed = true;
        }
        let result = {
            let write = writer.write(&job.frame);
            tokio::pin!(write);
            loop {
                tokio::select! {
                    result = &mut write => break result,
                    chunk = notifications.recv() => match chunk {
                        Some(chunk) => self.on_chunk(&chunk),
                        None => return Flow::End,
                    },
                    request = self.requests.recv() => match request {
                        Some(Request::Send(command, reply)) => self.on_send(command, reply),
                        Some(Request::Refresh(capabilities, reply)) => {
                            self.on_refresh(&capabilities, reply);
                        }
                        Some(Request::Close) | None => return Flow::End,
                    },
                }
            }
        };
        self.last_write_done = Some(Instant::now());
        match result {
            Ok(()) => self.on_write_ok(job.tag),
            Err(TransportError::Disconnected) => return Flow::End,
            Err(TransportError::Write(e)) => self.on_write_err(job.tag, e),
        }
        Flow::Continue
    }

    fn on_write_ok(&mut self, tag: Tag) {
        let now = Instant::now();
        match tag {
            Tag::Handshake => self.handshake_written(),
            Tag::Internal => {}
            Tag::Command { id, last: true } => {
                if let Some(i) = self.pending.iter().position(|p| p.id == id) {
                    if has_readback(&self.pending[i].command) {
                        self.pending[i].stage =
                            Stage::Written { deadline: now + CONFIRM_WAIT, requeried: false };
                    } else {
                        self.finish(i, Ok(WriteOutcome::Unconfirmed));
                    }
                }
            }
            Tag::ConfirmQuery { id, last: true } => {
                if let Some(p) = self.pending.iter_mut().find(|p| p.id == id) {
                    p.stage = Stage::Written { deadline: now + CONFIRM_WAIT, requeried: true };
                }
            }
            Tag::Refresh { id, last: true } => {
                if let Some(reply) = self.refreshes.remove(&id) {
                    let _ = reply.send(Ok(()));
                }
            }
            Tag::Command { .. } | Tag::ConfirmQuery { .. } | Tag::Refresh { .. } => {}
        }
    }

    /// A failed write fails only its own request; the session goes on.
    fn on_write_err(&mut self, tag: Tag, error: String) {
        if let Some(id) = tag.request_id() {
            self.queue.retain(|j| j.tag.request_id() != Some(id));
        }
        match tag {
            Tag::Handshake => self.handshake_written(),
            Tag::Internal => {}
            Tag::Command { id, .. } => {
                if let Some(i) = self.pending.iter().position(|p| p.id == id) {
                    self.finish(i, Err(CommandError::Transport(TransportError::Write(error))));
                }
            }
            Tag::ConfirmQuery { id, .. } => {
                if let Some(i) = self.pending.iter().position(|p| p.id == id) {
                    let outcome = verdict(&self.pending[i]);
                    self.finish(i, Ok(outcome));
                }
            }
            Tag::Refresh { id, .. } => {
                if let Some(reply) = self.refreshes.remove(&id) {
                    let _ = reply.send(Err(CommandError::Transport(TransportError::Write(error))));
                }
            }
        }
    }

    fn handshake_written(&mut self) {
        self.handshake_left = self.handshake_left.saturating_sub(1);
        if self.handshake_left == 0 {
            self.next_round = Some(Instant::now() + REQUERY_INTERVAL);
        }
    }

    // ------------------------------------------------------------ reading

    fn on_chunk(&mut self, chunk: &[u8]) {
        let at = std_now();
        self.log(LogEntry::Rx { at, chunk: chunk.to_vec() });
        let model = self.model;
        let mut known = false;
        for event in self.codec.feed(chunk) {
            match event {
                Event::Unknown { .. } | Event::Malformed { .. } => {
                    self.log(LogEntry::Undecoded { at, event });
                    continue;
                }
                // Write acknowledgements carry no state; the Rx entry has the bytes.
                Event::Acknowledged { .. } => continue,
                _ => {}
            }
            known = true;
            self.state.send_if_modified(|s| {
                let mut changed = apply_event(model, &mut s.values, &event, at);
                if s.phase == Phase::Handshaking {
                    s.phase = Phase::Responding;
                    changed = true;
                }
                changed
            });
            self.resolve_with(&event);
        }
        if known && self.missing().is_empty() {
            self.mark_loaded();
        }
    }

    /// Settles every armed command the event is a report for.
    fn resolve_with(&mut self, event: &Event) {
        let mut confirmed = Vec::new();
        for (i, p) in self.pending.iter_mut().enumerate() {
            if !p.armed {
                continue;
            }
            match compare(&p.command, event) {
                Some(true) => confirmed.push(i),
                Some(false) => p.mismatch = true,
                None => {}
            }
        }
        for i in confirmed.into_iter().rev() {
            self.finish(i, Ok(WriteOutcome::Confirmed));
        }
    }

    fn missing(&self) -> Vec<Capability> {
        let state = self.state.borrow();
        self.readable.iter().copied().filter(|&c| !has_value(&state.values, c)).collect()
    }

    fn mark_loaded(&mut self) {
        self.next_round = None;
        self.state.send_if_modified(|s| {
            if matches!(s.phase, Phase::Loaded | Phase::Closed) {
                return false;
            }
            s.phase = Phase::Loaded;
            true
        });
    }

    // ------------------------------------------------------------- timers

    fn next_deadline(&self) -> Option<Instant> {
        let waits = self.pending.iter().filter_map(|p| match p.stage {
            Stage::Written { deadline, .. } => Some(deadline),
            Stage::Queued | Stage::Requerying => None,
        });
        waits.chain(self.next_round).chain(self.front_ready_at()).min()
    }

    fn on_timer(&mut self) {
        let now = Instant::now();
        if self.next_round.is_some_and(|t| t <= now) {
            self.requery_round(now);
        }
        let due: Vec<usize> = self
            .pending
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p.stage, Stage::Written { deadline, .. } if deadline <= now))
            .map(|(i, _)| i)
            .collect();
        for i in due.into_iter().rev() {
            self.confirmation_window_over(i);
        }
    }

    /// Asks again for what is still missing. After the last round has had its
    /// 1800 ms to be answered the session counts as loaded anyway.
    fn requery_round(&mut self, now: Instant) {
        let missing = self.missing();
        if missing.is_empty() || self.rounds >= MAX_ROUNDS {
            self.mark_loaded();
            return;
        }
        self.rounds += 1;
        self.next_round = Some(now + REQUERY_INTERVAL);
        if let Ok(frames) = self.codec.query(&missing) {
            self.enqueue_frames(frames, |_| Tag::Internal);
        }
    }

    /// No decisive report within the window: query once more, then give up.
    fn confirmation_window_over(&mut self, index: usize) {
        let p = &self.pending[index];
        let Stage::Written { requeried, .. } = p.stage else { return };
        let (id, capability) = (p.id, p.capability);
        if p.mismatch || requeried || !self.readable.contains(&capability) {
            let outcome = verdict(p);
            self.finish(index, Ok(outcome));
            return;
        }
        match self.codec.query(&[capability]) {
            Ok(frames) if !frames.is_empty() => {
                self.enqueue_frames(frames, |last| Tag::ConfirmQuery { id, last });
                self.pending[index].stage = Stage::Requerying;
            }
            _ => self.finish(index, Ok(WriteOutcome::Unconfirmed)),
        }
    }

    // ----------------------------------------------------------- requests

    fn on_send(&mut self, command: Command, reply: CommandReply) {
        if let Err(e) = self.firmware_gate(&command) {
            let _ = reply.send(Err(e));
            return;
        }
        let frames = match self.codec.encode(&command) {
            Ok(frames) if !frames.is_empty() => frames,
            Ok(_) => {
                let _ = reply.send(Err(CommandError::Encode(
                    rose_proto::EncodeError::InvalidValue("command produced no frames"),
                )));
                return;
            }
            Err(e) => {
                let _ = reply.send(Err(CommandError::Encode(e)));
                return;
            }
        };
        let id = self.take_id();
        self.pending.push(Pending {
            id,
            capability: capability_of(&command),
            command,
            reply,
            stage: Stage::Queued,
            armed: false,
            mismatch: false,
        });
        self.publish_pending();
        self.enqueue_frames(frames, |last| Tag::Command { id, last });
    }

    fn on_refresh(&mut self, capabilities: &[Capability], reply: RefreshReply) {
        match self.codec.query(capabilities) {
            Err(e) => {
                let _ = reply.send(Err(CommandError::Encode(e)));
            }
            Ok(frames) if frames.is_empty() => {
                let _ = reply.send(Ok(()));
            }
            Ok(frames) => {
                let id = self.take_id();
                self.refreshes.insert(id, reply);
                self.enqueue_frames(frames, |last| Tag::Refresh { id, last });
            }
        }
    }

    /// Capability-level and value-level thresholds from the model. With an
    /// unknown firmware version an applicable threshold cannot be met.
    fn firmware_gate(&self, command: &Command) -> Result<(), CommandError> {
        let capability = capability_of(command);
        let value = threshold_value(command);
        let needed = self
            .model
            .thresholds
            .iter()
            .filter(|t| t.capability == capability && t.value.is_none_or(|v| value == Some(v)))
            .map(|t| t.min_firmware)
            .max();
        let Some(min_firmware) = needed else { return Ok(()) };
        let current = self.state.borrow().values.firmware.as_ref().and_then(|f| f.value.number);
        match current {
            Some(c) if c >= min_firmware => Ok(()),
            _ => Err(CommandError::Firmware { min_firmware, current }),
        }
    }

    fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Settles pending command `index`; drops its frames still in the queue.
    fn finish(&mut self, index: usize, result: Result<WriteOutcome, CommandError>) {
        let p = self.pending.remove(index);
        self.queue.retain(|j| j.tag.request_id() != Some(p.id));
        let _ = p.reply.send(result);
        self.publish_pending();
    }

    fn publish_pending(&self) {
        let mut capabilities: Vec<Capability> = Vec::new();
        for p in &self.pending {
            if !capabilities.contains(&p.capability) {
                capabilities.push(p.capability);
            }
        }
        self.state.send_if_modified(|s| {
            if s.pending == capabilities {
                return false;
            }
            s.pending = capabilities;
            true
        });
    }

    fn log(&self, entry: LogEntry) {
        // No receivers is normal.
        let _ = self.log.send(entry);
    }

    /// The session is over: the last snapshot stays, every waiter fails.
    fn shut_down(&mut self) {
        self.queue.clear();
        self.codec.reset();
        self.state.send_modify(|s| {
            s.phase = Phase::Closed;
            s.pending.clear();
        });
        for p in self.pending.drain(..) {
            let _ = p.reply.send(Err(CommandError::Closed));
        }
        for (_, reply) in self.refreshes.drain() {
            let _ = reply.send(Err(CommandError::Closed));
        }
        self.requests.close();
        while let Ok(request) = self.requests.try_recv() {
            match request {
                Request::Send(_, reply) => {
                    let _ = reply.send(Err(CommandError::Closed));
                }
                Request::Refresh(_, reply) => {
                    let _ = reply.send(Err(CommandError::Closed));
                }
                Request::Close => {}
            }
        }
    }
}

fn verdict(p: &Pending) -> WriteOutcome {
    if p.mismatch { WriteOutcome::Mismatch } else { WriteOutcome::Unconfirmed }
}

/// Capabilities the session waits for before calling the state loaded: the
/// model's, plus battery and firmware (every family reads them), minus those
/// that never report on request (find, time sync) and those the codec has no
/// query for. Judged on a throwaway codec so no sequence number is spent.
fn readable_capabilities(model: &'static ModelSpec) -> Vec<Capability> {
    let mut probe = codec_for(model);
    let mut candidates = vec![Capability::Battery, Capability::Firmware];
    for &c in model.capabilities {
        if !candidates.contains(&c) {
            candidates.push(c);
        }
    }
    candidates
        .into_iter()
        .filter(|c| !matches!(c, Capability::FindDevice | Capability::TimeSync))
        .filter(|&c| probe.query(&[c]).is_ok())
        .collect()
}
