//! The Session core's rules, driven by a simulated headphone and a virtual
//! clock: the test's device loop writes what the core hands out, hands each
//! frame to the simulator, feeds its replies back, and moves time to the
//! core's next deadline.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use rose_proto::adv::unhex;
use rose_proto::families::sum8;
use rose_proto::models::{MODELS, by_id};
use rose_proto::sim::{Behavior, SimHeadphone};
use rose_proto::{
    Capability, Command, Family, FindTarget, Frame, Gesture, LocalTime, ModelSpec, NoiseMode,
    PromptLanguage, Side, SpatialContent, SpatialMode, TouchSlot, codec_for,
};

use super::apply::has_value;
use super::{Output, Session, readable_capabilities};
use crate::CommandError;
use crate::link::TransportError;
use crate::setting::{admit, capability_of, has_readback};
use crate::state::{LogEntry, Phase, WriteOutcome};

type Settled<T> = (Instant, Result<T, CommandError>);

const LOCAL_TIME: LocalTime =
    LocalTime { year: 2026, month: 11, day: 20, hour: 9, minute: 5, second: 8 };

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn h(s: &str) -> Vec<u8> {
    unhex(s).expect("hex")
}

/// `DD 00 <ltvs> CS AA` with the checksum over everything before it.
fn dd_frame(ltvs: &str) -> Vec<u8> {
    let mut f = vec![0xdd, 0x00];
    f.extend(h(ltvs));
    f.push(sum8(&f));
    f.push(0xaa);
    f
}

fn model(id: &str) -> &'static ModelSpec {
    &by_id(id)[0]
}

/// The first model of `family` that offers more than one noise mode.
fn noise_model(family: fn(Family) -> bool) -> &'static ModelSpec {
    MODELS
        .iter()
        .find(|m| family(m.family) && m.has(Capability::NoiseMode) && m.noise_modes.len() > 1)
        .expect("the family has a noise-mode model")
}

fn families() -> [fn(Family) -> bool; 4] {
    [
        |f| matches!(f, Family::F8(_)),
        |f| matches!(f, Family::Zt(_)),
        |f| matches!(f, Family::RsCommon),
        |f| matches!(f, Family::RsCommonV2(_)),
    ]
}

struct Rig {
    model: &'static ModelSpec,
    session: Session,
    sim: SimHeadphone,
    start: Instant,
    now: Instant,
    write_time: Duration,
    writes: Vec<(Instant, Frame)>,
    failures: VecDeque<String>,
    sent: HashMap<u64, Settled<WriteOutcome>>,
    refreshed: HashMap<u64, Settled<()>>,
    log: Vec<LogEntry>,
    state_changes: usize,
}

impl Rig {
    fn new(id: &str) -> Self {
        Self::for_model(model(id))
    }

    fn for_model(model: &'static ModelSpec) -> Self {
        let start = Instant::now();
        Self {
            model,
            session: Session::new(model, start, LOCAL_TIME, None),
            sim: SimHeadphone::new(model),
            start,
            now: start,
            write_time: Duration::ZERO,
            writes: Vec::new(),
            failures: VecDeque::new(),
            sent: HashMap::new(),
            refreshed: HashMap::new(),
            log: Vec::new(),
            state_changes: 0,
        }
    }

    fn loaded(id: &str) -> Self {
        let mut rig = Self::new(id);
        rig.load();
        rig
    }

    fn frames(&self) -> Vec<Frame> {
        self.writes.iter().map(|(_, f)| f.clone()).collect()
    }

    fn phase(&self) -> Phase {
        self.session.state().phase
    }

    fn collect(&mut self) {
        if self.session.take_state_changed() {
            self.state_changes += 1;
        }
        while let Some(output) = self.session.pop_output() {
            match output {
                Output::Sent { id, result } => {
                    self.sent.insert(id, (self.now, result));
                }
                Output::Refreshed { id, result } => {
                    self.refreshed.insert(id, (self.now, result));
                }
                Output::Log(entry) => self.log.push(entry),
            }
        }
    }

    fn write_due(&mut self) {
        while let Some(frame) = self.session.next_write(self.now) {
            self.writes.push((self.now, frame.clone()));
            self.now += self.write_time;
            let result = match self.failures.pop_front() {
                Some(error) => Err(error),
                None => Ok(()),
            };
            let written = result.is_ok();
            self.session.written(result, self.now);
            if written {
                for notification in self.sim.write(&frame) {
                    self.session.feed(&notification, self.now);
                }
            }
        }
        self.collect();
    }

    fn advance(&mut self, by: Duration) {
        let end = self.now + by;
        loop {
            self.write_due();
            match self.session.next_deadline() {
                Some(deadline) if deadline <= end => {
                    self.now = self.now.max(deadline);
                    self.session.tick(self.now);
                }
                _ => break,
            }
        }
        self.now = self.now.max(end);
    }

    fn load(&mut self) {
        for _ in 0..200 {
            if self.phase() == Phase::Loaded {
                self.advance(ms(3000));
                return;
            }
            self.advance(ms(100));
        }
        panic!("{}: never loaded, phase {:?}", self.model.id, self.phase());
    }

    fn feed(&mut self, chunk: &[u8]) {
        self.session.feed(chunk, self.now);
        self.collect();
    }

    fn send(&mut self, command: Command) -> u64 {
        let id = self.session.send(command);
        self.collect();
        id
    }

    /// Runs the device loop until the send settles; at most 10 s.
    fn settle(&mut self, id: u64) -> Settled<WriteOutcome> {
        for _ in 0..100 {
            if let Some(settled) = self.sent.remove(&id) {
                return settled;
            }
            self.advance(ms(100));
        }
        panic!("{}: send {id} never settled", self.model.id);
    }

    fn send_settled(&mut self, command: Command) -> Result<WriteOutcome, CommandError> {
        let id = self.send(command);
        self.settle(id).1
    }

    fn value_of(&self, capability: Capability) -> bool {
        has_value(&self.session.state().values, capability)
    }
}

fn readable(model: &'static ModelSpec) -> Vec<Capability> {
    readable_capabilities(model)
}

fn query_frames(model: &'static ModelSpec, capabilities: &[Capability]) -> Vec<Frame> {
    codec_for(model).query(capabilities).expect("queryable")
}

/// Every setter the table could offer, with every value the model lists;
/// `admit` and the codec decide which ones the model takes.
fn candidates(model: &'static ModelSpec) -> Vec<Command> {
    let mut commands = Vec::new();
    commands.extend(model.noise_modes.iter().map(|&m| Command::SetNoiseMode(m)));
    commands.extend(model.anc_levels.iter().map(|&l| Command::SetAncLevel(l)));
    commands.extend(model.transparency_levels.iter().map(|&l| Command::SetTransparencyLevel(l)));
    commands.extend(model.eq_presets.iter().map(|o| Command::SetEqPreset(o.value)));
    commands.extend(model.bass_boost_levels.iter().map(|&l| Command::SetBassBoost(l)));
    commands.extend(model.audio_modes.iter().map(|o| Command::SetAudioMode(o.value)));
    commands.extend(model.prompt_volume_levels.iter().map(|&l| Command::SetPromptVolume(l)));
    commands.extend((0..=3).map(Command::SetGainLevel));
    commands.extend((0..=3).map(Command::SetHearingProtection));
    commands
        .extend([PromptLanguage::Chinese, PromptLanguage::English].map(Command::SetPromptLanguage));
    commands.extend(
        [SpatialMode::Off, SpatialMode::Fixed, SpatialMode::HeadTracking]
            .map(Command::SetSpatialMode),
    );
    commands.extend(
        [SpatialContent::Music, SpatialContent::Movie, SpatialContent::Game, SpatialContent::Tv]
            .map(Command::SetSpatialContent),
    );
    if let [first, second, ..] = model.noise_modes {
        commands.push(Command::SetAncCycle(vec![*first, *second]));
    }
    if let [only, ..] = model.noise_modes {
        commands.push(Command::SetAncCycle(vec![*only]));
    }
    commands.extend([5, 10].map(|bands| Command::SetCustomEq(vec![1; bands])));
    for on in [true, false] {
        commands.extend([
            Command::SetGameMode(on),
            Command::SetMultipoint(on),
            Command::SetTouchEnabled(on),
            Command::SetEarDetection(on),
            Command::SetHideSearch(on),
            Command::SetSpatialAudio(on),
            Command::SetEarAdaptive(on),
            Command::SetTapEnabled(on),
            Command::SetIndependentMicActive(on),
            Command::SetIndependentMicMode(on),
        ]);
    }
    for &slot in model.touch_slots {
        for option in model.touch_actions {
            commands.push(Command::SetTouchAction { slot, action: option.value });
            commands.push(Command::SetTapAction { slot, action: option.value });
        }
    }
    commands
}

/// The commands the model takes whose outcome the device reports back.
fn setters(model: &'static ModelSpec) -> Vec<Command> {
    let mut probe = codec_for(model);
    candidates(model)
        .into_iter()
        .filter(|c| admit(model, c).is_ok() && has_readback(c) && probe.encode(c).is_ok())
        .collect()
}

fn queryable(model: &'static ModelSpec, capability: Capability) -> bool {
    codec_for(model).query(&[capability]).is_ok()
}

#[test]
fn handshake_frames_go_in_order_each_after_the_write_gap_and_its_own_delay() {
    for model in MODELS {
        let mut probe = codec_for(model);
        let init = probe.init_sequence();
        let gap = ms(u64::from(probe.transport().write_gap_ms));
        let mut expected: Vec<Frame> = init.iter().map(|s| s.frame.clone()).collect();
        let mut delays: Vec<u64> = init.iter().map(|s| u64::from(s.delay_ms)).collect();
        if model.has(Capability::TimeSync) {
            let sync = probe.encode(&Command::SyncTime(LOCAL_TIME)).unwrap();
            delays.extend(sync.iter().map(|_| 0));
            expected.extend(sync);
        }
        let mut rig = Rig::for_model(model);
        rig.write_time = ms(20);
        rig.advance(ms(2000));
        assert_eq!(rig.frames()[..expected.len()], expected, "{}", model.id);

        let mut done = None;
        for ((started, _), delay) in rig.writes.iter().zip(delays) {
            let ready = match done {
                Some(done) => done + gap + ms(delay),
                None => rig.start + ms(delay),
            };
            assert_eq!(*started, ready, "{}", model.id);
            done = Some(*started + ms(20));
        }
    }
}

#[test]
fn i5_handshake_is_thirteen_frames_a_hundred_milliseconds_apart() {
    let mut rig = Rig::new("EARFREE_I5");
    rig.advance(ms(2000));
    assert_eq!(rig.writes.len(), 13);
    for pair in rig.writes.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= ms(100), "write gap {:?}", pair[1].0 - pair[0].0);
    }
}

#[test]
fn loaded_once_every_readable_capability_has_reported() {
    for model in MODELS {
        let mut rig = Rig::for_model(model);
        assert_eq!(rig.phase(), Phase::Handshaking, "{}", model.id);
        rig.load();
        for capability in readable(model) {
            assert!(rig.value_of(capability), "{} {capability:?}", model.id);
        }
        assert!(rig.state_changes > 0, "{}", model.id);
        assert!(rig.session.next_deadline().is_none(), "{}: nothing left to wait for", model.id);
    }
}

#[test]
fn the_first_report_moves_the_session_from_handshaking_to_responding() {
    let mut rig = Rig::new("EARFREE_I5");
    assert_eq!(rig.phase(), Phase::Handshaking);
    rig.feed(&h("09ff00000106020e000000010020"));
    assert_eq!(rig.phase(), Phase::Responding);
    assert_eq!(rig.state_changes, 1);
}

#[test]
fn a_silent_capability_is_requeried_alone_every_1800ms_for_four_rounds_then_loaded_anyway() {
    let mut rig = Rig::new("EARFREE_I5");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    rig.advance(ms(2000));
    let handshake_done = rig.writes.last().expect("handshake written").0;
    let handshake = rig.writes.len();
    assert_eq!(handshake, 13);
    assert_eq!(rig.phase(), Phase::Responding);

    let round = query_frames(rig.model, &[Capability::NoiseMode]);
    assert_eq!(round.len(), 1);
    rig.advance(ms(8000) - (rig.now - handshake_done));
    assert_eq!(rig.phase(), Phase::Responding);
    let frames = rig.frames();
    assert_eq!(frames.len(), handshake + 4);
    for (r, (at, frame)) in rig.writes[handshake..].iter().enumerate() {
        assert_eq!(frame, &round[0], "round {r}");
        assert_eq!(*at, handshake_done + ms(1800) * (r as u32 + 1), "round {r}");
    }

    rig.advance(ms(1000));
    assert_eq!(rig.phase(), Phase::Loaded);
    rig.advance(Duration::from_secs(30));
    assert_eq!(rig.writes.len(), handshake + 4);
}

#[test]
fn a_v2_requery_names_only_the_fields_still_missing() {
    let mut rig = Rig::new("EARFEEL_I7");
    rig.sim.set(Capability::Battery, Behavior::Silent);
    rig.sim.set(Capability::EqPreset, Behavior::Silent);
    rig.advance(ms(500));
    let init = codec_for(rig.model).init_sequence();
    assert_eq!(rig.frames(), init.iter().map(|s| s.frame.clone()).collect::<Vec<_>>());
    assert_eq!(rig.phase(), Phase::Responding);
    let values = &rig.session.state().values;
    assert_eq!(values.firmware.as_ref().unwrap().value.number, Some(304));

    rig.advance(ms(1800));
    let frames = rig.frames();
    assert_eq!(frames.len(), init.len() + 1);
    let requery = &frames[init.len()];
    let body = &requery[3..3 + requery[2] as usize];
    assert_eq!(body[0], 0xfa);
    let ids = &body[1..];
    assert!(ids.contains(&0x0c), "battery missing: {ids:02x?}");
    assert!(ids.contains(&0x2a), "eq missing: {ids:02x?}");
    assert!(!ids.contains(&0x0d), "firmware was reported: {ids:02x?}");
    assert!(!ids.contains(&0x09), "noise mode was reported: {ids:02x?}");
}

#[test]
fn a_time_syncing_model_gets_the_given_local_time_after_the_handshake() {
    let mut rig = Rig::new("ASTROX");
    rig.advance(ms(500));
    let mut probe = codec_for(rig.model);
    let mut expected: Vec<Frame> = probe.init_sequence().into_iter().map(|s| s.frame).collect();
    expected.extend(probe.encode(&Command::SyncTime(LOCAL_TIME)).unwrap());
    assert_eq!(rig.frames(), expected);
    let sync = rig.frames().pop().unwrap();
    assert_eq!((sync[2], sync[3]), (0x08, 0x35));
    assert_eq!(&sync[4..11], [0x14, 0x1a, 0x0b, 0x14, 0x09, 0x05, 0x08]);
}

#[test]
fn every_offered_setter_value_ends_confirmed_through_the_simulator() {
    let mut tested = 0;
    for model in MODELS {
        let mut rig = Rig::for_model(model);
        rig.load();
        for command in setters(model) {
            let outcome = rig.send_settled(command.clone());
            assert_eq!(outcome, Ok(WriteOutcome::Confirmed), "{} {command:?}", model.id);
            tested += 1;
        }
        assert!(rig.session.state().pending.is_empty(), "{}", model.id);
    }
    assert!(tested > 500, "{tested}");
}

#[test]
fn a_write_is_pending_for_its_capability_until_its_outcome_is_known() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let changes = rig.state_changes;
    let asked = another_noise_mode(&rig);
    let id = rig.send(Command::SetNoiseMode(asked));
    assert_eq!(rig.session.state().pending, [Capability::NoiseMode]);
    assert_eq!(rig.state_changes, changes + 1);
    assert_eq!(rig.settle(id).1, Ok(WriteOutcome::Confirmed));
    assert!(rig.session.state().pending.is_empty());
    let noise = rig.session.state().values.noise_mode.as_ref().unwrap().value;
    assert_eq!(noise, asked);
}

#[test]
fn a_command_is_written_as_the_codec_encodes_it() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let before = rig.writes.len();
    let command = Command::SetNoiseMode(NoiseMode::Anc);
    rig.send_settled(command.clone()).unwrap();
    let mut probe = codec_for(rig.model);
    probe.init_sequence();
    assert_eq!(rig.writes[before].1, probe.encode(&command).unwrap()[0]);
    assert_eq!(rig.writes.len(), before + 1);
}

fn another_noise_mode(rig: &Rig) -> NoiseMode {
    let current = rig.session.state().values.noise_mode.as_ref().unwrap().value;
    *rig.model.noise_modes.iter().find(|&&m| m != current).expect("a second mode")
}

#[test]
fn ignored_by_the_device_ends_mismatch_without_a_requery() {
    for family in families() {
        let model = noise_model(family);
        let mut rig = Rig::for_model(model);
        rig.load();
        rig.sim.set(Capability::NoiseMode, Behavior::Ignored);
        let before = rig.writes.len();
        let asked = another_noise_mode(&rig);
        let outcome = rig.send_settled(Command::SetNoiseMode(asked));
        assert_eq!(outcome, Ok(WriteOutcome::Mismatch), "{}", model.id);
        assert_eq!(rig.writes.len(), before + 1, "{}: a report arrived, so no re-query", model.id);
        let shown = rig.session.state().values.noise_mode.as_ref().unwrap().value;
        assert_ne!(shown, asked, "{}", model.id);
    }
}

#[test]
fn silent_on_a_readable_capability_ends_unconfirmed_after_exactly_one_requery() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let before = rig.writes.len();
    let shown = rig.session.state().values.noise_mode.as_ref().unwrap().value;
    let command = Command::SetNoiseMode(another_noise_mode(&rig));
    let (at, outcome) = {
        let id = rig.send(command);
        rig.settle(id)
    };
    assert_eq!(outcome, Ok(WriteOutcome::Unconfirmed));
    assert!(at - rig.writes[before].0 >= Duration::from_secs(2));
    let frames = rig.frames();
    assert_eq!(frames.len(), before + 2);
    assert_eq!(frames[before + 1], query_frames(rig.model, &[Capability::NoiseMode])[0]);
    rig.advance(Duration::from_secs(30));
    assert_eq!(rig.writes.len(), before + 2, "the setter is never resent");
    assert!(rig.session.state().pending.is_empty());
    assert_eq!(
        rig.session.state().values.noise_mode.as_ref().unwrap().value,
        shown,
        "a written value is never shown as the device's"
    );
}

#[test]
fn silent_ends_unconfirmed_after_exactly_one_requery_in_every_family() {
    let mut tested = 0;
    for model in MODELS {
        let mut rig = Rig::for_model(model);
        rig.load();
        for command in setters(model) {
            let capability = capability_of(&command);
            if !queryable(model, capability) {
                continue;
            }
            rig.sim.set(capability, Behavior::Silent);
            let before = rig.writes.len();
            let outcome = rig.send_settled(command.clone());
            assert_eq!(outcome, Ok(WriteOutcome::Unconfirmed), "{} {command:?}", model.id);
            let setter_frames = codec_for(model).encode(&command).unwrap().len();
            assert_eq!(rig.writes.len(), before + setter_frames + 1, "{} {command:?}", model.id);
            rig.sim.set(capability, Behavior::Normal);
            tested += 1;
        }
    }
    assert!(tested > 500, "{tested}");
}

#[test]
fn the_requery_answer_can_confirm_a_silent_write() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let before = rig.writes.len();
    let id = rig.send(Command::SetNoiseMode(NoiseMode::Anc));
    rig.advance(ms(500));
    assert_eq!(rig.writes.len(), before + 1);
    rig.sim.set(Capability::NoiseMode, Behavior::Normal);
    rig.advance(ms(1500));
    assert_eq!(rig.writes.len(), before + 2);
    assert_eq!(rig.settle(id).1, Ok(WriteOutcome::Confirmed));
}

#[test]
fn a_failed_confirmation_query_settles_with_the_verdict_so_far() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let id = rig.send(Command::SetNoiseMode(NoiseMode::Anc));
    rig.advance(ms(100));
    rig.failures.push_back("boom".into());
    assert_eq!(rig.settle(id).1, Ok(WriteOutcome::Unconfirmed));
}

#[test]
fn commands_without_read_back_end_written_after_their_write() {
    let mut tested = 0;
    for model in MODELS.iter().filter(|m| m.has(Capability::FindDevice)) {
        let gap = ms(u64::from(codec_for(model).transport().write_gap_ms));
        let mut rig = Rig::for_model(model);
        rig.load();
        for &target in model.find_targets {
            let before = rig.writes.len();
            let sent = rig.now;
            let id = rig.send(Command::FindDevice(target));
            let (at, outcome) = rig.settle(id);
            assert_eq!(outcome, Ok(WriteOutcome::Written), "{} {target:?}", model.id);
            assert!(rig.writes.len() > before, "{} {target:?}", model.id);
            assert!(at - sent <= gap, "{} {target:?}: waited for a report", model.id);
            tested += 1;
        }
    }
    assert!(tested > 0);

    let mut rig = Rig::loaded("ASTROX");
    let outcome = rig.send_settled(Command::SyncTime(LOCAL_TIME));
    assert_eq!(outcome, Ok(WriteOutcome::Written));
    let mut rig = Rig::loaded("EARFREE_I5");
    let before = rig.writes.len();
    let outcome = rig.send_settled(Command::FindDevice(FindTarget::Stop));
    assert_eq!(outcome, Ok(WriteOutcome::Written));
    assert_eq!(rig.writes.len(), before + 1);
}

#[test]
fn unoffered_capabilities_and_values_are_refused_without_a_frame() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let before = rig.writes.len();
    let id = rig.send(Command::SetBassBoost(1));
    assert_eq!(rig.sent[&id].1, Err(CommandError::NotOffered(Capability::BassBoost)));
    let id = rig.send(Command::SetPromptVolume(0));
    assert_eq!(rig.sent[&id].1, Err(CommandError::NotAnOption(Capability::PromptVolume)));
    assert!(rig.session.state().pending.is_empty());
    rig.advance(Duration::from_secs(5));
    assert_eq!(rig.writes.len(), before);
}

#[test]
fn the_firmware_gate_uses_the_reported_version() {
    let mut rig = Rig::new("EARFEEL_I7");
    let id = rig.send(Command::SetPromptVolume(0));
    assert_eq!(
        rig.sent[&id].1,
        Err(CommandError::Firmware { min_firmware: 304, current: None }),
        "the version has not been reported"
    );
    assert!(rig.writes.is_empty());
    rig.load();
    let before = rig.writes.len();

    rig.feed(&dd_frame("04 0d 03 00 02"));
    let id = rig.send(Command::SetPromptVolume(0));
    assert_eq!(
        rig.sent[&id].1,
        Err(CommandError::Firmware { min_firmware: 304, current: Some(302) })
    );
    assert_eq!(rig.writes.len(), before);

    let id = rig.send(Command::SetPromptVolume(1));
    assert!(!rig.sent.contains_key(&id), "accepted, waiting for its report");
    assert_eq!(rig.session.state().pending, [Capability::PromptVolume]);
    assert_eq!(rig.settle(id).1, Ok(WriteOutcome::Confirmed));

    rig.feed(&dd_frame("04 0d 03 00 04"));
    let id = rig.send(Command::SetPromptVolume(0));
    assert!(!rig.sent.contains_key(&id), "accepted, waiting for its report");
    assert_eq!(rig.settle(id).1, Ok(WriteOutcome::Confirmed));
}

#[test]
fn a_failed_write_fails_only_its_request_and_drops_its_queued_frames() {
    let multi = MODELS
        .iter()
        .find_map(|m| {
            let mut probe = codec_for(m);
            setters(m)
                .into_iter()
                .find(|c| probe.encode(c).is_ok_and(|f| f.len() > 1))
                .map(|c| (m, c))
        })
        .expect("a model with a multi-frame command");
    let (model, command) = multi;
    let mut rig = Rig::for_model(model);
    rig.load();
    let before = rig.writes.len();
    rig.failures.push_back("boom".into());
    let id = rig.send(command);
    rig.advance(ms(2000));
    let failed = rig.sent.remove(&id).expect("settled").1;
    assert_eq!(failed, Err(CommandError::Transport(TransportError::Write("boom".into()))));
    assert_eq!(rig.writes.len(), before + 1, "the rest of its frames were dropped");
    assert_eq!(rig.phase(), Phase::Loaded);
    assert!(rig.session.state().pending.is_empty());

    let next = setters(model).into_iter().find(|c| capability_of(c) == Capability::NoiseMode);
    let next = next.unwrap_or_else(|| setters(model).remove(0));
    assert_eq!(rig.send_settled(next), Ok(WriteOutcome::Confirmed));
}

#[test]
fn a_failed_write_of_a_single_frame_command_fails_only_that_request() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.failures.push_back("boom".into());
    let failed = rig.send_settled(Command::SetGameMode(true));
    assert_eq!(failed, Err(CommandError::Transport(TransportError::Write("boom".into()))));
    assert_eq!(rig.phase(), Phase::Loaded);
    assert!(rig.session.state().pending.is_empty());
    let outcome = rig.send_settled(Command::SetNoiseMode(NoiseMode::Anc));
    assert_eq!(outcome, Ok(WriteOutcome::Confirmed));
}

#[test]
fn refresh_queries_every_readable_capability_and_settles_when_written() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let before = rig.writes.len();
    let id = rig.session.refresh();
    let want = query_frames(rig.model, &readable(rig.model));
    let mut got = Vec::new();
    while got.len() < want.len() {
        rig.collect();
        assert!(!rig.refreshed.contains_key(&id), "settled before the last frame was written");
        rig.now = rig.now.max(rig.session.next_deadline().expect("a frame is queued"));
        got.push(rig.session.next_write(rig.now).expect("due"));
        rig.session.written(Ok(()), rig.now);
    }
    rig.collect();
    assert_eq!(got, want);
    assert_eq!(rig.refreshed[&id].1, Ok(()));
    assert_eq!(rig.writes.len(), before);
}

#[test]
fn a_failed_refresh_write_fails_the_refresh() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.failures.push_back("boom".into());
    let id = rig.session.refresh();
    rig.advance(ms(5000));
    assert_eq!(
        rig.refreshed[&id].1,
        Err(CommandError::Transport(TransportError::Write("boom".into())))
    );
}

#[test]
fn log_carries_tx_rx_and_undecoded() {
    let mut rig = Rig::new("EARFREE_I5");
    rig.advance(ms(2000));
    let tx: Vec<&Frame> = rig
        .log
        .iter()
        .filter_map(|e| match e {
            LogEntry::Tx { frame, .. } => Some(frame),
            _ => None,
        })
        .collect();
    assert_eq!(tx.len(), 13);
    assert_eq!(tx.into_iter().cloned().collect::<Vec<_>>(), rig.frames());

    rig.log.clear();
    let wind = h("09ff00000106020e000000010020");
    let junk = h("09ff00000199990b00001e");
    rig.feed(&wind);
    rig.feed(&junk);
    assert_eq!(rig.log.len(), 3);
    assert!(matches!(&rig.log[0], LogEntry::Rx { chunk, .. } if *chunk == wind));
    assert!(matches!(&rig.log[1], LogEntry::Rx { chunk, .. } if *chunk == junk));
    assert!(matches!(&rig.log[2], LogEntry::Undecoded { .. }));
}

#[test]
fn v2_keeps_the_cached_case_cell_with_its_own_time_others_replace() {
    let mut rig = Rig::new("EARFEEL_I7");
    let first = rig.now;
    rig.feed(&dd_frame("04 0c e4 32 50"));
    rig.now += Duration::from_secs(5);
    let second = rig.now;
    rig.feed(&dd_frame("04 0c ff 32 50"));
    let battery = rig.session.state().values.battery.clone().unwrap();
    assert_eq!(battery.at, second);
    let left = battery.value.left.unwrap();
    assert_eq!((left.value.raw, left.at), (0xff, second));
    let case = battery.value.case.unwrap();
    assert_eq!((case.value.percent, case.at), (Some(80), first));
}

#[test]
fn i7_invalid_in_case_reading_preserves_the_saved_level_and_time() {
    let mut rig = Rig::new("EARFEEL_I7");
    let invalid = dd_frame("04 0c e5 32 50");
    rig.feed(&invalid);
    let battery = rig.session.state().values.battery.as_ref().unwrap();
    assert_eq!(battery.value.case.unwrap().value.percent, None);

    rig.feed(&dd_frame("04 0c e4 32 46"));
    let saved = rig.session.state().values.battery.as_ref().unwrap().value.case.unwrap();
    assert_eq!(saved.value.percent, Some(70));
    rig.now += ms(5000);
    rig.session = Session::new(rig.model, rig.now, LOCAL_TIME, Some(saved));
    rig.feed(&invalid);
    let battery = rig.session.state().values.battery.as_ref().unwrap();
    assert_eq!(battery.value.case, Some(saved));
}

#[test]
fn i5_keeps_the_case_level_after_the_earbuds_leave_the_case() {
    let zt_battery = |payload: &str| {
        let mut f = h(&format!("09ff0000010101110000{payload}"));
        f.push(sum8(&f));
        f
    };
    let mut rig = Rig::new("EARFREE_I5");
    let in_case = rig.now;
    rig.feed(&zt_battery("0164620101 50"));
    rig.now += Duration::from_secs(5);
    let taken_out = rig.now;
    rig.feed(&zt_battery("01646200 00 ff"));
    let battery = rig.session.state().values.battery.clone().unwrap();
    assert_eq!(battery.at, taken_out);
    let left = battery.value.left.unwrap();
    assert_eq!((left.value.charging, left.at), (Some(false), taken_out));
    let case = battery.value.case.unwrap();
    assert_eq!((case.value.percent, case.at), (Some(80), in_case));
}

#[test]
fn close_settles_every_send_and_refresh_with_closed() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let send = rig.send(Command::SetNoiseMode(NoiseMode::Anc));
    let refresh = rig.session.refresh();
    rig.session.close();
    rig.collect();
    assert_eq!(rig.sent[&send].1, Err(CommandError::Closed));
    assert_eq!(rig.refreshed[&refresh].1, Err(CommandError::Closed));
    let state = rig.session.state();
    assert_eq!(state.phase, Phase::Closed);
    assert!(state.pending.is_empty());
    assert!(state.values.battery.is_some(), "the last snapshot stays");
    assert!(rig.state_changes > 0);
    assert!(rig.session.next_write(rig.now + Duration::from_secs(60)).is_none());
}

#[test]
fn close_settles_a_refresh_whose_last_frame_is_in_flight() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let refresh = rig.session.refresh();
    let frames = query_frames(rig.model, &readable(rig.model)).len();
    for i in 0..frames {
        rig.now = rig.now.max(rig.session.next_deadline().expect("a frame is queued"));
        rig.session.next_write(rig.now).expect("due");
        if i + 1 < frames {
            rig.session.written(Ok(()), rig.now);
        }
    }
    rig.session.close();
    rig.collect();
    assert_eq!(rig.refreshed[&refresh].1, Err(CommandError::Closed));
}

#[test]
fn a_newer_write_to_the_same_setting_supersedes_an_unwritten_one() {
    let mut rig = Rig::loaded("EARFREE_I5");
    let before = rig.writes.len();
    let first = rig.send(Command::SetNoiseMode(NoiseMode::Normal));
    let second = rig.send(Command::SetNoiseMode(NoiseMode::Wind));
    rig.collect();
    assert_eq!(rig.sent[&first].1, Ok(WriteOutcome::Superseded));
    assert_eq!(rig.settle(second).1, Ok(WriteOutcome::Confirmed));
    assert_eq!(rig.writes.len(), before + 1, "superseded queued frame was dropped");
    assert!(rig.session.state().pending.is_empty());
    assert_eq!(rig.session.state().values.noise_mode.as_ref().unwrap().value, NoiseMode::Wind);
}

#[test]
fn a_newer_write_supersedes_a_waiting_one_and_cancels_its_requery() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let before = rig.writes.len();
    let first = rig.send(Command::SetNoiseMode(NoiseMode::Normal));
    rig.advance(ms(500));
    assert_eq!(rig.writes.len(), before + 1);
    assert_eq!(rig.session.state().pending, [Capability::NoiseMode]);

    rig.sim.set(Capability::NoiseMode, Behavior::Normal);
    let second = rig.send(Command::SetNoiseMode(NoiseMode::Wind));
    rig.collect();
    assert_eq!(rig.sent[&first].1, Ok(WriteOutcome::Superseded));
    assert_eq!(rig.settle(second).1, Ok(WriteOutcome::Confirmed));
    assert_eq!(rig.writes.len(), before + 2, "no confirmation query was sent for the first write");
    assert!(rig.session.state().pending.is_empty());
}

#[test]
fn a_refused_write_does_not_supersede_a_pending_one() {
    let mut rig = Rig::loaded("EARFREE_I5");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let first = rig.send(Command::SetNoiseMode(NoiseMode::Normal));
    rig.advance(ms(200));
    let refused = rig.send(Command::SetNoiseMode(NoiseMode::DeepAnc));
    rig.collect();
    assert_eq!(rig.sent[&refused].1, Err(CommandError::NotAnOption(Capability::NoiseMode)));
    assert!(!rig.sent.contains_key(&first));
    rig.sim.set(Capability::NoiseMode, Behavior::Normal);
    assert_eq!(rig.settle(first).1, Ok(WriteOutcome::Confirmed));
}

#[test]
fn writes_to_different_settings_or_touch_slots_do_not_supersede() {
    let mut rig = Rig::loaded("ASTROX");
    let switch = rig.send(Command::SetSpatialAudio(true));
    let mode = rig.send(Command::SetSpatialMode(SpatialMode::Fixed));
    rig.collect();
    assert!(!rig.sent.contains_key(&switch));
    assert_eq!(rig.settle(switch).1, Ok(WriteOutcome::Confirmed));
    assert_eq!(rig.settle(mode).1, Ok(WriteOutcome::Confirmed));

    let mut rig = Rig::loaded("EARFREE_I5");
    let left_single = TouchSlot { side: Side::Left, gesture: Gesture::Single };
    let right_single = TouchSlot { side: Side::Right, gesture: Gesture::Single };
    let left = rig.send(Command::SetTouchAction { slot: left_single, action: 1 });
    let right = rig.send(Command::SetTouchAction { slot: right_single, action: 2 });
    rig.collect();
    assert!(!rig.sent.contains_key(&left));
    assert_eq!(rig.settle(left).1, Ok(WriteOutcome::Confirmed));
    assert_eq!(rig.settle(right).1, Ok(WriteOutcome::Confirmed));

    let first_left = rig.send(Command::SetTouchAction { slot: left_single, action: 1 });
    let second_left = rig.send(Command::SetTouchAction { slot: left_single, action: 2 });
    rig.collect();
    assert_eq!(rig.sent[&first_left].1, Ok(WriteOutcome::Superseded));
    assert_eq!(rig.settle(second_left).1, Ok(WriteOutcome::Confirmed));
}

#[test]
fn v2_ack_frame_is_ignored_without_logging_undecoded_or_confirming() {
    let mut rig = Rig::loaded("BUDSFEEL_MK2");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let id = rig.send(Command::SetNoiseMode(NoiseMode::Normal));
    rig.advance(ms(200));
    rig.log.clear();
    rig.feed(&h("dd0101feddaa"));
    assert!(rig.log.iter().all(|e| !matches!(e, LogEntry::Undecoded { .. })));
    assert!(!rig.sent.contains_key(&id), "ACK carries no state and must not confirm the write");
    assert_eq!(rig.settle(id).1, Ok(WriteOutcome::Unconfirmed));
}

#[test]
fn delayed_confirmation_retries_after_stale_readback_until_device_reports_new_value() {
    let mut rig = Rig::loaded("BUDSFEEL_MK2");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let before = rig.writes.len();
    let expected_query = query_frames(rig.model, &[Capability::NoiseMode])[0].clone();
    let query_body = &expected_query[3..expected_query.len() - 2];
    let id = rig.send(Command::SetNoiseMode(NoiseMode::Anc));
    rig.write_due();
    assert_eq!(rig.writes.len(), before + 1);
    let setter_frame = rig.writes[before].1.clone();

    rig.feed(&h("dd0101feddaa"));
    assert_eq!(rig.session.state().values.noise_mode.as_ref().unwrap().value, NoiseMode::Normal);
    assert!(!rig.sent.contains_key(&id));

    for attempt in 1..=2 {
        rig.advance(ms(1000));
        assert_eq!(rig.writes.len(), before + 1 + attempt);
        let sent_frame = &rig.writes.last().unwrap().1;
        assert_eq!(&sent_frame[3..sent_frame.len() - 2], query_body);
        rig.feed(&dd_frame("02 09 02"));
        assert_eq!(
            rig.session.state().values.noise_mode.as_ref().unwrap().value,
            NoiseMode::Normal
        );
        assert!(!rig.sent.contains_key(&id), "stale reply #{attempt} must not settle yet");
    }

    rig.advance(ms(1000));
    assert_eq!(rig.writes.len(), before + 4);
    let sent_frame = &rig.writes.last().unwrap().1;
    assert_eq!(&sent_frame[3..sent_frame.len() - 2], query_body);
    rig.feed(&dd_frame("02 09 01"));
    assert_eq!(rig.sent.remove(&id).map(|(_, r)| r), Some(Ok(WriteOutcome::Confirmed)));
    assert_eq!(rig.session.state().values.noise_mode.as_ref().unwrap().value, NoiseMode::Anc);
    assert!(rig.session.state().pending.is_empty());
    assert_eq!(rig.writes.iter().filter(|(_, f)| *f == setter_frame).count(), 1);

    rig.advance(Duration::from_secs(30));
    assert_eq!(rig.writes.len(), before + 4);
}

#[test]
fn persistent_stale_readback_settles_mismatch_after_bounded_confirm_queries() {
    let cases = [
        ("BUDSFEEL_MK2", NoiseMode::Anc, NoiseMode::Normal, dd_frame("02 09 02")),
        ("EARFREE_I5", NoiseMode::Wind, NoiseMode::Anc, h("09ff00000106020e000100000020")),
    ];
    for (id, asked, old, stale_reply) in cases {
        let mut rig = Rig::loaded(id);
        rig.sim.set(Capability::NoiseMode, Behavior::Silent);
        let before = rig.writes.len();
        let cmd_id = rig.send(Command::SetNoiseMode(asked));
        rig.write_due();
        let sent_at = rig.now;
        let setter_frame = rig.writes[before].1.clone();

        for attempt in 1..=5 {
            rig.advance(ms(1000));
            assert_eq!(rig.writes.len(), before + 1 + attempt, "{id} attempt {attempt}");
            rig.feed(&stale_reply);
            if attempt < 5 {
                assert!(!rig.sent.contains_key(&cmd_id), "{id} attempt {attempt}");
            }
        }

        assert!(!rig.sent.contains_key(&cmd_id), "{id}: waits for the 5th window");
        rig.advance(ms(1000));
        let (settled_at, outcome) = rig.sent.remove(&cmd_id).expect("settled");
        assert_eq!(outcome, Ok(WriteOutcome::Mismatch), "{id}");
        assert!(settled_at - sent_at >= Duration::from_secs(6), "{id}");
        assert_eq!(rig.writes.len(), before + 6, "{id}");
        assert_eq!(rig.writes.iter().filter(|(_, f)| *f == setter_frame).count(), 1, "{id}");
        assert_eq!(rig.session.state().values.noise_mode.as_ref().unwrap().value, old, "{id}");
        assert!(rig.session.state().pending.is_empty(), "{id}");

        rig.advance(Duration::from_secs(30));
        assert_eq!(rig.writes.len(), before + 6, "{id}");
    }
}

#[test]
fn confirm_retries_stop_when_a_follow_up_query_goes_unanswered() {
    let mut rig = Rig::loaded("BUDSFEEL_MK2");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let before = rig.writes.len();
    let id = rig.send(Command::SetNoiseMode(NoiseMode::Anc));
    rig.write_due();
    let sent_at = rig.now;

    rig.advance(ms(1000));
    assert_eq!(rig.writes.len(), before + 2);
    rig.feed(&dd_frame("02 09 02"));
    assert!(!rig.sent.contains_key(&id));

    rig.advance(ms(1000));
    assert_eq!(rig.writes.len(), before + 3);
    assert!(!rig.sent.contains_key(&id));

    rig.advance(ms(1000));
    let (settled_at, outcome) = rig.sent.remove(&id).expect("settled");
    assert_eq!(outcome, Ok(WriteOutcome::Mismatch));
    assert!(settled_at - sent_at >= Duration::from_secs(3));
    assert_eq!(rig.writes.len(), before + 3);
    assert_eq!(rig.session.state().values.noise_mode.as_ref().unwrap().value, NoiseMode::Normal);
    assert!(rig.session.state().pending.is_empty());

    rig.advance(Duration::from_secs(30));
    assert_eq!(rig.writes.len(), before + 3);
}

#[test]
fn prompt_push_confirms_immediately_with_zero_confirm_queries() {
    for family in families() {
        let model = noise_model(family);
        let gap = ms(u64::from(codec_for(model).transport().write_gap_ms));
        let mut rig = Rig::for_model(model);
        rig.load();
        let before = rig.writes.len();
        let sent_at = rig.now;
        let asked = another_noise_mode(&rig);
        let id = rig.send(Command::SetNoiseMode(asked));
        let (settled_at, outcome) = rig.settle(id);
        assert_eq!(outcome, Ok(WriteOutcome::Confirmed), "{}", model.id);
        assert!(settled_at - sent_at <= gap, "{}", model.id);
        assert_eq!(rig.writes.len(), before + 1, "{}", model.id);
        rig.advance(Duration::from_secs(10));
        assert_eq!(rig.writes.len(), before + 1, "{}", model.id);
    }
}

#[test]
fn a_newer_write_supersedes_during_stale_readback_retries() {
    let mut rig = Rig::loaded("BUDSFEEL_MK2");
    rig.sim.set(Capability::NoiseMode, Behavior::Silent);
    let before = rig.writes.len();
    let first = rig.send(Command::SetNoiseMode(NoiseMode::Anc));
    rig.advance(ms(1000));
    assert_eq!(rig.writes.len(), before + 2);
    rig.feed(&dd_frame("02 09 02"));
    assert!(!rig.sent.contains_key(&first));

    rig.advance(ms(200));
    rig.sim.set(Capability::NoiseMode, Behavior::Normal);
    let second = rig.send(Command::SetNoiseMode(NoiseMode::Transparency));
    rig.collect();
    assert_eq!(rig.sent[&first].1, Ok(WriteOutcome::Superseded));
    assert_eq!(rig.settle(second).1, Ok(WriteOutcome::Confirmed));
    assert_eq!(rig.writes.len(), before + 3);
    assert_eq!(
        rig.session.state().values.noise_mode.as_ref().unwrap().value,
        NoiseMode::Transparency
    );
    assert!(rig.session.state().pending.is_empty());
}
