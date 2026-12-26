//! The Session core: one connection's control exchange with a headphone, from
//! the handshake to the disconnect, as a state machine with no I/O. It decides
//! each write's [`WriteOutcome`].
//!
//! The driver feeds it notification chunks, requests and write results, each
//! stamped with the current time, and asks it for the next frame to write and
//! the next deadline. The core never reads a clock and never sleeps; what it
//! decided comes back as [`Output`]s and as the [`DeviceState`] it owns.

mod apply;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rose_proto::{
    BatteryCell, Capability, Codec, Command, EncodeError, Event, Frame, LocalTime, ModelSpec,
    codec_for,
};

use crate::setting::{
    Target, admit, capability_of, compare, has_readback, target_of, threshold_value,
};
use crate::state::{DeviceState, LogEntry, Phase, Reported, Values, WriteOutcome};
use crate::{CommandError, link::TransportError};
use apply::{apply_event, has_value};

/// V2 rule, applied to every family: missing capabilities are asked again
/// this often, at most [`MAX_ROUNDS`] times.
const REQUERY_INTERVAL: Duration = Duration::from_millis(1800);
const MAX_ROUNDS: u8 = 4;
/// How long a written command waits for a report, and again after each
/// confirmation query.
const CONFIRM_WAIT: Duration = Duration::from_secs(1);
/// Maximum number of confirmation queries sent after a silent write whose
/// earlier read-backs still reported a different value.
const MAX_CONFIRM_QUERIES: u8 = 5;

/// What the core decided, for the driver to deliver.
#[derive(Debug)]
pub(crate) enum Output {
    /// The outcome of the command [`Session::send`] returned `id` for.
    Sent {
        id: u64,
        result: Result<WriteOutcome, CommandError>,
    },
    /// The outcome of the refresh [`Session::refresh`] returned `id` for.
    Refreshed {
        id: u64,
        result: Result<(), CommandError>,
    },
    Log(LogEntry),
}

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
    /// A confirmation query that follows a silent write or stale read-back.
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
    summary: Option<String>,
}

/// When a queued frame may start: the write gap after the previous write
/// completes, plus the frame's own delay.
struct Pacing {
    started: Instant,
    last_write_done: Option<Instant>,
    gap: Duration,
}

impl Pacing {
    fn ready_at(&self, job: &Job) -> Instant {
        let delay = Duration::from_millis(u64::from(job.delay_ms));
        match self.last_write_done {
            Some(done) => done + self.gap + delay,
            None => self.started + delay,
        }
    }
}

enum Stage {
    /// Frames are queued or being written.
    Queued,
    /// Written; waiting for a report until `deadline`.
    Written { deadline: Instant, queries: u8 },
    /// Confirmation query `queries` is queued, not yet written.
    Requerying { queries: u8 },
}

struct Pending {
    id: u64,
    command: Command,
    capability: Capability,
    stage: Stage,
    /// The last frame has started its write: reports now answer this command.
    armed: bool,
    /// A report of the targeted field differed from the requested value.
    mismatch: bool,
    /// A differing report arrived during the current confirmation query round.
    round_mismatch: bool,
}

pub(crate) struct Session {
    model: &'static ModelSpec,
    codec: Box<dyn Codec>,
    state: DeviceState,
    /// The case cell an earlier session saved for this device.
    saved_case: Option<Reported<BatteryCell>>,
    state_changed: bool,
    outputs: VecDeque<Output>,
    queue: VecDeque<Job>,
    pacing: Pacing,
    in_flight: Option<Tag>,
    /// Capabilities the device can be asked for and reports a value of.
    readable: Vec<Capability>,
    handshake_left: usize,
    rounds: u8,
    next_round: Option<Instant>,
    pending: Vec<Pending>,
    next_id: u64,
}

impl Session {
    /// A session that has just connected at `now`, with the handshake queued.
    /// `local_time` is what a time-syncing model is told the time is;
    /// `saved_case` is the case cell an earlier session saved for this device.
    pub(crate) fn new(
        model: &'static ModelSpec,
        now: Instant,
        local_time: LocalTime,
        saved_case: Option<Reported<BatteryCell>>,
    ) -> Self {
        let codec = codec_for(model);
        let mut session = Self {
            model,
            saved_case,
            pacing: Pacing {
                started: now,
                last_write_done: None,
                gap: Duration::from_millis(u64::from(codec.transport().write_gap_ms)),
            },
            codec,
            state: DeviceState {
                model,
                phase: Phase::Handshaking,
                values: Values::default(),
                pending: Vec::new(),
            },
            state_changed: false,
            outputs: VecDeque::new(),
            queue: VecDeque::new(),
            in_flight: None,
            readable: readable_capabilities(model),
            handshake_left: 0,
            rounds: 0,
            next_round: None,
            pending: Vec::new(),
            next_id: 0,
        };
        session.enqueue_handshake(now, local_time);
        session
    }

    pub(crate) fn state(&self) -> &DeviceState {
        &self.state
    }

    /// Whether [`Self::state`] changed since the last call.
    pub(crate) fn take_state_changed(&mut self) -> bool {
        std::mem::take(&mut self.state_changed)
    }

    /// The next decision for the driver to deliver, oldest first.
    pub(crate) fn pop_output(&mut self) -> Option<Output> {
        self.outputs.pop_front()
    }

    /// When the core next wants [`Self::next_write`] or [`Self::tick`] called:
    /// the nearest of the queue head's pacing time, the re-query round and a
    /// write-confirmation window.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        let waits = self.pending.iter().filter_map(|p| match p.stage {
            Stage::Written { deadline, .. } => Some(deadline),
            Stage::Queued | Stage::Requerying { .. } => None,
        });
        let front = self.queue.front().map(|job| self.pacing.ready_at(job));
        waits.chain(self.next_round).chain(front).min()
    }

    /// Takes the queue head when its pacing time has passed. The driver
    /// writes the frame and reports the result with [`Self::written`] before
    /// asking again; a command whose last frame starts here is armed.
    pub(crate) fn next_write(&mut self, now: Instant) -> Option<Frame> {
        let pacing = &self.pacing;
        let job = self.queue.pop_front_if(|job| pacing.ready_at(job) <= now)?;
        self.log(LogEntry::Tx { at: now, frame: job.frame.clone(), summary: job.summary });
        if let Tag::Command { id, last: true } = job.tag
            && let Some(p) = self.pending.iter_mut().find(|p| p.id == id)
        {
            p.armed = true;
        }
        self.in_flight = Some(job.tag);
        Some(job.frame)
    }

    /// The result of the write [`Self::next_write`] handed out. A failed
    /// write fails only its own request; the session goes on.
    pub(crate) fn written(&mut self, result: Result<(), String>, now: Instant) {
        let tag = self.in_flight.take().expect("written without a write in flight");
        self.pacing.last_write_done = Some(now);
        match result {
            Ok(()) => self.on_write_ok(tag, now),
            Err(error) => self.on_write_err(tag, error, now),
        }
    }

    /// One notification chunk from the device.
    pub(crate) fn feed(&mut self, chunk: &[u8], now: Instant) {
        let events = self.codec.feed(chunk);
        let decoded: Vec<String> = events.iter().filter_map(describe_event).collect();
        let summary = (!decoded.is_empty()).then(|| decoded.join(", "));
        self.log(LogEntry::Rx { at: now, chunk: chunk.to_vec(), summary });
        let mut known = false;
        for event in events {
            match event {
                Event::Unknown { .. } | Event::Malformed { .. } => {
                    self.log(LogEntry::Undecoded { at: now, event });
                    continue;
                }
                Event::Acknowledged { .. } => continue,
                _ => {}
            }
            known = true;
            let mut changed =
                apply_event(self.model, &mut self.state.values, self.saved_case, &event, now);
            if self.state.phase == Phase::Handshaking {
                self.state.phase = Phase::Responding;
                changed = true;
            }
            self.state_changed |= changed;
            self.resolve_with(&event);
        }
        if known && self.missing().is_empty() {
            self.mark_loaded();
        }
    }

    /// Runs what is due at `now`: the re-query round and confirmation windows.
    pub(crate) fn tick(&mut self, now: Instant) {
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

    /// Admits the command (capability offered, value from the model's lists),
    /// gates on firmware threshold, encodes and queues it. The result comes
    /// back as [`Output::Sent`] with the returned id.
    pub(crate) fn send(&mut self, command: Command) -> u64 {
        let id = self.take_id();
        match self.prepare(&command) {
            Ok(frames) => {
                let summary = describe_command(&command);
                if let Some(target) = target_of(&command) {
                    self.supersede(target);
                }
                self.pending.push(Pending {
                    id,
                    capability: capability_of(&command),
                    command,
                    stage: Stage::Queued,
                    armed: false,
                    mismatch: false,
                    round_mismatch: false,
                });
                self.sync_pending();
                self.enqueue_frames(frames, |last| Tag::Command { id, last }, Some(summary));
            }
            Err(e) => self.outputs.push_back(Output::Sent { id, result: Err(e) }),
        }
        id
    }

    /// Queues a query of every readable capability. The result comes back as
    /// [`Output::Refreshed`] with the returned id once the queries are
    /// written.
    pub(crate) fn refresh(&mut self) -> u64 {
        let id = self.take_id();
        match self.codec.query(&self.readable) {
            Err(e) => {
                let result = Err(CommandError::Encode(e));
                self.outputs.push_back(Output::Refreshed { id, result });
            }
            Ok(frames) if frames.is_empty() => {
                self.outputs.push_back(Output::Refreshed { id, result: Ok(()) });
            }
            Ok(frames) => self.enqueue_frames(
                frames,
                |last| Tag::Refresh { id, last },
                Some("Refresh".to_owned()),
            ),
        }
        id
    }

    /// The session is over: the last snapshot stays, every waiter fails with
    /// [`CommandError::Closed`].
    pub(crate) fn close(&mut self) {
        self.codec.reset();
        let unsettled_refreshes = self.queue.iter().map(|job| job.tag).chain(self.in_flight);
        for tag in unsettled_refreshes {
            if let Tag::Refresh { id, last: true } = tag {
                let result = Err(CommandError::Closed);
                self.outputs.push_back(Output::Refreshed { id, result });
            }
        }
        self.queue.clear();
        self.in_flight = None;
        for p in self.pending.drain(..) {
            self.outputs.push_back(Output::Sent { id: p.id, result: Err(CommandError::Closed) });
        }
        self.state.phase = Phase::Closed;
        self.state.pending.clear();
        self.state_changed = true;
    }

    fn enqueue_handshake(&mut self, now: Instant, local_time: LocalTime) {
        for step in self.codec.init_sequence() {
            self.queue.push_back(Job {
                frame: step.frame,
                delay_ms: step.delay_ms,
                tag: Tag::Handshake,
                summary: Some("Handshake".to_owned()),
            });
            self.handshake_left += 1;
        }
        if self.handshake_left == 0 {
            self.next_round = Some(now + REQUERY_INTERVAL);
        }
        if self.model.has(Capability::TimeSync)
            && let Ok(frames) = self.codec.encode(&Command::SyncTime(local_time))
        {
            for frame in frames {
                self.queue.push_back(Job {
                    frame,
                    delay_ms: 0,
                    tag: Tag::Internal,
                    summary: Some("SyncTime".to_owned()),
                });
            }
        }
    }

    fn enqueue_frames(
        &mut self,
        frames: Vec<Frame>,
        tag: impl Fn(bool) -> Tag,
        summary: Option<String>,
    ) {
        let n = frames.len();
        for (i, frame) in frames.into_iter().enumerate() {
            self.queue.push_back(Job {
                frame,
                delay_ms: 0,
                tag: tag(i + 1 == n),
                summary: summary.clone(),
            });
        }
    }

    fn on_write_ok(&mut self, tag: Tag, now: Instant) {
        match tag {
            Tag::Handshake => self.handshake_written(now),
            Tag::Internal => {}
            Tag::Command { id, last: true } => {
                if let Some(i) = self.pending.iter().position(|p| p.id == id) {
                    if has_readback(&self.pending[i].command) {
                        self.pending[i].stage =
                            Stage::Written { deadline: now + CONFIRM_WAIT, queries: 0 };
                    } else {
                        self.finish(i, Ok(WriteOutcome::Written));
                    }
                }
            }
            Tag::ConfirmQuery { id, last: true } => {
                if let Some(p) = self.pending.iter_mut().find(|p| p.id == id)
                    && let Stage::Requerying { queries } = p.stage
                {
                    p.stage = Stage::Written { deadline: now + CONFIRM_WAIT, queries };
                }
            }
            Tag::Refresh { id, last: true } => {
                self.outputs.push_back(Output::Refreshed { id, result: Ok(()) });
            }
            Tag::Command { .. } | Tag::ConfirmQuery { .. } | Tag::Refresh { .. } => {}
        }
    }

    fn on_write_err(&mut self, tag: Tag, error: String, now: Instant) {
        if let Some(id) = tag.request_id() {
            self.queue.retain(|j| j.tag.request_id() != Some(id));
        }
        match tag {
            Tag::Handshake => self.handshake_written(now),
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
                let result = Err(CommandError::Transport(TransportError::Write(error)));
                self.outputs.push_back(Output::Refreshed { id, result });
            }
        }
    }

    fn handshake_written(&mut self, now: Instant) {
        self.handshake_left = self.handshake_left.saturating_sub(1);
        if self.handshake_left == 0 {
            self.next_round = Some(now + REQUERY_INTERVAL);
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
                Some(false) => {
                    p.mismatch = true;
                    p.round_mismatch = true;
                }
                None => {}
            }
        }
        for i in confirmed.into_iter().rev() {
            self.finish(i, Ok(WriteOutcome::Confirmed));
        }
    }

    fn missing(&self) -> Vec<Capability> {
        self.readable.iter().copied().filter(|&c| !has_value(&self.state.values, c)).collect()
    }

    fn mark_loaded(&mut self) {
        self.next_round = None;
        if matches!(self.state.phase, Phase::Loaded | Phase::Closed) {
            return;
        }
        self.state.phase = Phase::Loaded;
        self.state_changed = true;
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
            self.enqueue_frames(
                frames,
                |_| Tag::Internal,
                Some(format!("Requery #{}", self.rounds)),
            );
        }
    }

    /// No decisive report within the window: query again up to
    /// [`MAX_CONFIRM_QUERIES`] times when an earlier query returned a stale
    /// value, otherwise settle with the verdict so far.
    fn confirmation_window_over(&mut self, index: usize) {
        let p = &self.pending[index];
        let Stage::Written { queries, .. } = p.stage else { return };
        let should_query = if queries == 0 {
            !p.mismatch
        } else {
            p.round_mismatch && queries < MAX_CONFIRM_QUERIES
        };
        let (id, capability) = (p.id, p.capability);
        if !should_query || !self.readable.contains(&capability) {
            let outcome = verdict(p);
            self.finish(index, Ok(outcome));
            return;
        }
        let next = queries + 1;
        match self.codec.query(&[capability]) {
            Ok(frames) if !frames.is_empty() => {
                self.enqueue_frames(
                    frames,
                    |last| Tag::ConfirmQuery { id, last },
                    Some(format!("ConfirmQuery({capability:?}) #{next}")),
                );
                self.pending[index].stage = Stage::Requerying { queries: next };
                self.pending[index].round_mismatch = false;
            }
            _ => {
                let outcome = verdict(&self.pending[index]);
                self.finish(index, Ok(outcome));
            }
        }
    }

    fn prepare(&mut self, command: &Command) -> Result<Vec<Frame>, CommandError> {
        admit(self.model, command)?;
        self.firmware_gate(command)?;
        let frames = self.codec.encode(command).map_err(CommandError::Encode)?;
        if frames.is_empty() {
            return Err(CommandError::Encode(EncodeError::InvalidValue(
                "command produced no frames",
            )));
        }
        Ok(frames)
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
        let current = self.state.values.firmware.as_ref().and_then(|f| f.value.number);
        match current {
            Some(c) if c >= min_firmware => Ok(()),
            _ => Err(CommandError::Firmware { min_firmware, current }),
        }
    }

    fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Settles any pending write to the same Setting (or touch/tap slot) as
    /// `Superseded` and drops its queued frames and confirmation query.
    fn supersede(&mut self, target: Target) {
        let mut i = 0;
        while i < self.pending.len() {
            if target_of(&self.pending[i].command) == Some(target) {
                let p = self.pending.remove(i);
                self.queue.retain(|j| j.tag.request_id() != Some(p.id));
                self.outputs
                    .push_back(Output::Sent { id: p.id, result: Ok(WriteOutcome::Superseded) });
            } else {
                i += 1;
            }
        }
    }

    /// Settles pending command `index`; drops its frames still in the queue.
    fn finish(&mut self, index: usize, result: Result<WriteOutcome, CommandError>) {
        let p = self.pending.remove(index);
        self.queue.retain(|j| j.tag.request_id() != Some(p.id));
        self.outputs.push_back(Output::Sent { id: p.id, result });
        self.sync_pending();
    }

    fn sync_pending(&mut self) {
        let mut capabilities: Vec<Capability> = Vec::new();
        for p in &self.pending {
            if !capabilities.contains(&p.capability) {
                capabilities.push(p.capability);
            }
        }
        if self.state.pending != capabilities {
            self.state.pending = capabilities;
            self.state_changed = true;
        }
    }

    fn log(&mut self, entry: LogEntry) {
        self.outputs.push_back(Output::Log(entry));
    }
}

fn verdict(p: &Pending) -> WriteOutcome {
    if p.mismatch { WriteOutcome::Mismatch } else { WriteOutcome::Unconfirmed }
}

fn describe_command(command: &Command) -> String {
    match command {
        Command::SetNoiseMode(m) => format!("SetNoiseMode({m:?})"),
        Command::SetAncLevel(v) => format!("SetAncLevel({v})"),
        Command::SetTransparencyLevel(v) => format!("SetTransparencyLevel({v})"),
        Command::SetAncCycle(modes) => format!("SetAncCycle({modes:?})"),
        Command::SetEqPreset(v) => format!("SetEqPreset({v})"),
        Command::SetCustomEq(gains) => format!("SetCustomEq({gains:?})"),
        Command::SetBassBoost(v) => format!("SetBassBoost({v})"),
        Command::SetGameMode(b) => format!("SetGameMode({b})"),
        Command::SetMultipoint(b) => format!("SetMultipoint({b})"),
        Command::SetAudioMode(v) => format!("SetAudioMode({v})"),
        Command::SetTouchEnabled(b) => format!("SetTouchEnabled({b})"),
        Command::SetTouchAction { slot, action } => {
            format!("SetTouchAction({:?}.{:?}={action})", slot.side, slot.gesture)
        }
        Command::SetEarDetection(b) => format!("SetEarDetection({b})"),
        Command::SetPromptVolume(v) => format!("SetPromptVolume({v})"),
        Command::SetPromptLanguage(l) => format!("SetPromptLanguage({l:?})"),
        Command::FindDevice(t) => format!("FindDevice({t:?})"),
        Command::SetGainLevel(v) => format!("SetGainLevel({v})"),
        Command::SetHearingProtection(v) => format!("SetHearingProtection({v})"),
        Command::SetHideSearch(b) => format!("SetHideSearch({b})"),
        Command::SetSpatialAudio(b) => format!("SetSpatialAudio({b})"),
        Command::SetSpatialMode(m) => format!("SetSpatialMode({m:?})"),
        Command::SetSpatialContent(c) => format!("SetSpatialContent({c:?})"),
        Command::SetEarAdaptive(b) => format!("SetEarAdaptive({b})"),
        Command::SetTapEnabled(b) => format!("SetTapEnabled({b})"),
        Command::SetTapAction { slot, action } => {
            format!("SetTapAction({:?}.{:?}={action})", slot.side, slot.gesture)
        }
        Command::SetIndependentMicActive(b) => format!("SetIndependentMicActive({b})"),
        Command::SetIndependentMicMode(b) => format!("SetIndependentMicMode({b})"),
        Command::SyncTime(_) => "SyncTime".to_owned(),
    }
}

fn describe_cell(label: &str, cell: &BatteryCell) -> String {
    let pct = cell.percent.map_or_else(|| "--".to_owned(), |p| format!("{p}%"));
    let mut flags = String::new();
    if cell.charging == Some(true) {
        flags.push('+');
    }
    if cell.in_case == Some(true) {
        flags.push_str("(in)");
    }
    format!("{label}:{pct}{flags}")
}

fn describe_event(event: &Event) -> Option<String> {
    let text = match event {
        Event::Battery { left, right, case } => {
            let mut parts = Vec::new();
            if let Some(c) = left {
                parts.push(describe_cell("L", c));
            }
            if let Some(c) = right {
                parts.push(describe_cell("R", c));
            }
            if let Some(c) = case {
                parts.push(describe_cell("C", c));
            }
            if parts.is_empty() {
                "Battery".to_owned()
            } else {
                format!("Battery {}", parts.join(" "))
            }
        }
        Event::Firmware { display, .. } => format!("Firmware {display}"),
        Event::NoiseMode(m) => format!("NoiseMode({m:?})"),
        Event::AncLevel(v) => format!("AncLevel({v})"),
        Event::TransparencyLevel(v) => format!("TransparencyLevel({v})"),
        Event::AncCycle(modes) => format!("AncCycle({modes:?})"),
        Event::EqPreset(v) => format!("EqPreset({v})"),
        Event::CustomEq(gains) => format!("CustomEq({gains:?})"),
        Event::BassBoost(v) => format!("BassBoost({v})"),
        Event::GameMode(b) => format!("GameMode({b})"),
        Event::Multipoint(b) => format!("Multipoint({b})"),
        Event::AudioMode(v) => format!("AudioMode({v})"),
        Event::TouchEnabled(b) => format!("TouchEnabled({b})"),
        Event::TouchActions(list) => format!("TouchActions({} slots)", list.len()),
        Event::EarDetection(b) => format!("EarDetection({b})"),
        Event::PromptVolume(v) => format!("PromptVolume({v})"),
        Event::PromptLanguage(l) => format!("PromptLanguage({l:?})"),
        Event::FindStatus { left, right } => {
            let fmt = |v: Option<bool>| match v {
                Some(true) => "on",
                Some(false) => "off",
                None => "-",
            };
            format!("FindStatus(L:{}, R:{})", fmt(*left), fmt(*right))
        }
        Event::GainLevel(v) => format!("GainLevel({v})"),
        Event::HearingProtection(v) => format!("HearingProtection({v})"),
        Event::HideSearch(b) => format!("HideSearch({b})"),
        Event::SpatialAudio(b) => format!("SpatialAudio({b})"),
        Event::SpatialMode(m) => format!("SpatialMode({m:?})"),
        Event::SpatialContent(c) => format!("SpatialContent({c:?})"),
        Event::EarAdaptive(b) => format!("EarAdaptive({b})"),
        Event::TapEnabled(b) => format!("TapEnabled({b})"),
        Event::TapActions(list) => format!("TapActions({} slots)", list.len()),
        Event::IndependentMicActive(b) => format!("IndependentMicActive({b})"),
        Event::IndependentMicMode(b) => format!("IndependentMicMode({b})"),
        Event::Acknowledged { key } => format!("Ack {}", rose_proto::adv::hex(key)),
        Event::Unknown { .. } | Event::Malformed { .. } => return None,
    };
    Some(text)
}

/// Capabilities the session waits for before calling the state loaded: the
/// model's, minus those that never report on request (find, time sync) and
/// those the codec has no query for. Judged on a throwaway codec so no
/// sequence number is spent.
fn readable_capabilities(model: &'static ModelSpec) -> Vec<Capability> {
    let mut probe = codec_for(model);
    model
        .capabilities
        .iter()
        .copied()
        .filter(|c| !matches!(c, Capability::FindDevice | Capability::TimeSync))
        .filter(|&c| probe.query(&[c]).is_ok())
        .collect()
}
