//! The plain-data objects TSX sees: the model's capability description, the
//! device snapshot, scan results and log lines.
//!
//! Everything here is derived from a `rose-proto` / `rose-session` value; none
//! of it is state of its own.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use nsh_core::prelude::*;
use rose_proto::adv::hex;
use rose_proto::{BatteryCell, ModelSpec, OptionValue};
use rose_session::{Battery, DeviceState, Firmware, LogEntry, TouchSlotKey, Values};

use crate::names::{
    BatterySlotName, Cap, DevicePhase, EarTypeName, FamilyName, FindTargetName, GestureName,
    HandoffFailure, HandoffKind, LinkState, LogKind, NoiseModeName, PromptLanguageName, SeenVia,
    SideName, SpatialContentName, SpatialModeName, TransportName,
};

/// The key of a model in TSX: its model id, plus `#branch` for the per-prefix branches.
pub fn model_key(spec: &ModelSpec) -> String {
    match spec.branch {
        Some(branch) => format!("{}#{branch}", spec.id),
        None => spec.id.to_owned(),
    }
}

/// The model table spec behind a [`model_key`].
pub fn model_by_key(key: &str) -> Option<&'static ModelSpec> {
    match key.split_once('#') {
        Some((id, branch)) => rose_proto::models::by_key(id, Some(branch)),
        None => rose_proto::models::by_key(key, None),
    }
}

/// One entry of a model's option list: RoseLink's label name and the value the protocol takes.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct OptionView {
    /// RoseLink's name for the option (`POP`, `ldac`, `touch-anc-control`).
    pub name: String,
    /// The value commands and reports use.
    pub value: u32,
}

/// A key group and gesture the user can bind.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SlotView {
    /// The key group.
    pub side: SideName,
    /// The gesture.
    pub gesture: GestureName,
}

/// The bound action of one slot, as the device reported it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SlotAction {
    /// The key group.
    pub side: SideName,
    /// The gesture.
    pub gesture: GestureName,
    /// The action's option value (see the model's `touchActions`).
    pub action: u32,
}

/// A minimum firmware for a capability, or for one value of it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ThresholdView {
    /// The capability the threshold gates.
    pub capability: Cap,
    /// The gated value, when only one value needs the firmware.
    pub value: Option<u32>,
    /// RoseLink's integer firmware version.
    pub min_firmware: u32,
}

/// Everything the UI needs to know about a model, from the model table: what it offers and with which options.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ModelView {
    /// The model's key for `Rose.model`: the model id, `id#branch` for a per-prefix branch.
    pub key: String,
    /// RoseLink's enum name (`EARFREE_I5`).
    pub id: String,
    /// The per-prefix branch, when the configuration has several.
    pub branch: Option<String>,
    /// The name RoseLink shows (`EarFeel-i5`).
    pub display_name: String,
    /// The name the device advertises (`EARFREE-i5`).
    pub internal_name: String,
    /// The protocol family.
    pub family: FamilyName,
    /// The form factor.
    pub ear_type: EarTypeName,
    /// True when one battery is reported through the case slot.
    pub single_battery: bool,
    /// The battery slots the model reports.
    pub battery_slots: Vec<BatterySlotName>,
    /// The controls the model offers.
    pub capabilities: Vec<Cap>,
    /// The noise modes, in RoseLink's order.
    pub noise_modes: Vec<NoiseModeName>,
    /// The ANC levels the UI offers.
    pub anc_levels: Vec<u32>,
    /// The transparency levels the UI offers.
    pub transparency_levels: Vec<u32>,
    /// The prompt volume levels the UI offers.
    pub prompt_volume_levels: Vec<u32>,
    /// The bass-boost levels the UI offers.
    pub bass_boost_levels: Vec<u32>,
    /// The EQ presets.
    pub eq_presets: Vec<OptionView>,
    /// The audio modes.
    pub audio_modes: Vec<OptionView>,
    /// Multipoint is a value of the audio-mode byte (RoseLink `useAudioModeNotMulDeviceMode`): turning it on changes
    /// the audio mode, and choosing another audio mode turns it off.
    pub audio_multipoint_coupled: bool,
    /// The touch slots the user can bind.
    pub touch_slots: Vec<SlotView>,
    /// The actions a slot can be bound to.
    pub touch_actions: Vec<OptionView>,
    /// What find device can ring or stop: per earbud, both, stop.
    pub find_targets: Vec<FindTargetName>,
    /// The firmware gates.
    pub thresholds: Vec<ThresholdView>,
}

fn options(list: &[OptionValue]) -> Vec<OptionView> {
    list.iter().map(|o| OptionView { name: o.name.to_owned(), value: u32::from(o.value) }).collect()
}

fn levels(list: &[u8]) -> Vec<u32> {
    list.iter().map(|l| u32::from(*l)).collect()
}

impl ModelView {
    /// Describes `spec`.
    pub fn of(spec: &'static ModelSpec) -> Self {
        Self {
            key: model_key(spec),
            id: spec.id.to_owned(),
            branch: spec.branch.map(str::to_owned),
            display_name: spec.display_name.to_owned(),
            internal_name: spec.internal_name.to_owned(),
            family: spec.family.into(),
            ear_type: spec.ear_type.into(),
            single_battery: spec.single_battery(),
            battery_slots: spec.battery_slots.iter().map(|s| (*s).into()).collect(),
            capabilities: spec.capabilities.iter().map(|c| (*c).into()).collect(),
            noise_modes: spec.noise_modes.iter().map(|m| (*m).into()).collect(),
            anc_levels: levels(spec.anc_levels),
            transparency_levels: levels(spec.transparency_levels),
            prompt_volume_levels: levels(spec.prompt_volume_levels),
            bass_boost_levels: levels(spec.bass_boost_levels),
            eq_presets: options(spec.eq_presets),
            audio_modes: options(spec.audio_modes),
            audio_multipoint_coupled: spec.audio_multipoint_coupled,
            touch_slots: spec
                .touch_slots
                .iter()
                .map(|s| SlotView { side: s.side.into(), gesture: s.gesture.into() })
                .collect(),
            touch_actions: options(spec.touch_actions),
            find_targets: spec.find_targets.iter().map(|t| (*t).into()).collect(),
            thresholds: spec
                .thresholds
                .iter()
                .map(|t| ThresholdView {
                    capability: t.capability.into(),
                    value: t.value.map(u32::from),
                    min_firmware: t.min_firmware,
                })
                .collect(),
        }
    }
}

/// One battery slot as the device reported it. A slot the report left out is absent from
/// [`BatteryView`]; a slot present with no `percent` is one the device marked invalid.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct CellView {
    /// 0 to 100; absent when the value is not a valid percentage.
    pub percent: Option<u32>,
    /// Charging, when the family reports it.
    pub charging: Option<bool>,
    /// In the case, when the family reports it.
    pub in_case: Option<bool>,
    /// The wire byte.
    pub raw: u32,
}

impl From<&BatteryCell> for CellView {
    fn from(cell: &BatteryCell) -> Self {
        Self {
            percent: cell.percent.map(u32::from),
            charging: cell.charging,
            in_case: cell.in_case,
            raw: u32::from(cell.raw),
        }
    }
}

/// The battery slots of the last battery report. A missing slot means the device did not provide it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BatteryView {
    /// Left earbud.
    pub left: Option<CellView>,
    /// Right earbud.
    pub right: Option<CellView>,
    /// Case, or the single battery of a one-battery device.
    pub case: Option<CellView>,
}

impl From<&Battery> for BatteryView {
    fn from(b: &Battery) -> Self {
        Self {
            left: b.left.as_ref().map(|c| CellView::from(&c.value)),
            right: b.right.as_ref().map(|c| CellView::from(&c.value)),
            case: b.case.as_ref().map(|c| CellView::from(&c.value)),
        }
    }
}

/// The firmware version the device reported.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FirmwareView {
    /// RoseLink's rendering (`125`).
    pub display: String,
    /// As an integer for threshold comparison, when it parses.
    pub number: Option<u32>,
}

impl From<&Firmware> for FirmwareView {
    fn from(f: &Firmware) -> Self {
        Self { display: f.display.clone(), number: f.number }
    }
}

/// The device's reported values. A field is absent until the device reported it in this session;
/// no field is ever set from a write.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct ValuesView {
    /// Battery slots.
    pub battery: Option<BatteryView>,
    /// Firmware version.
    pub firmware: Option<FirmwareView>,
    /// The active noise mode.
    pub noise_mode: Option<NoiseModeName>,
    /// The ANC level.
    pub anc_level: Option<u32>,
    /// The transparency level.
    pub transparency_level: Option<u32>,
    /// The modes the touch cycle steps through.
    pub anc_cycle: Option<Vec<NoiseModeName>>,
    /// The EQ preset's option value.
    pub eq_preset: Option<u32>,
    /// Custom EQ band gains in dB.
    pub custom_eq: Option<Vec<i32>>,
    /// The bass-boost level.
    pub bass_boost: Option<u32>,
    /// Game (low latency) mode.
    pub game_mode: Option<bool>,
    /// Multipoint connection.
    pub multipoint: Option<bool>,
    /// The audio mode's option value.
    pub audio_mode: Option<u32>,
    /// Touch controls on or off.
    pub touch_enabled: Option<bool>,
    /// The bound action per touch slot.
    pub touch_actions: Option<Vec<SlotAction>>,
    /// Ear detection.
    pub ear_detection: Option<bool>,
    /// The prompt volume level.
    pub prompt_volume: Option<u32>,
    /// The prompt language.
    pub prompt_language: Option<PromptLanguageName>,
    /// The left earbud is ringing.
    pub find_left: Option<bool>,
    /// The right earbud is ringing.
    pub find_right: Option<bool>,
    /// The gain level.
    pub gain_level: Option<u32>,
    /// The hearing-protection level.
    pub hearing_protection: Option<u32>,
    /// The hide-search switch.
    pub hide_search: Option<bool>,
    /// Spatial audio on or off.
    pub spatial_audio: Option<bool>,
    /// Spatial audio head tracking.
    pub spatial_mode: Option<SpatialModeName>,
    /// The spatial-audio content profile.
    pub spatial_content: Option<SpatialContentName>,
    /// Ear-adaptive tuning.
    pub ear_adaptive: Option<bool>,
    /// Tap control on or off.
    pub tap_enabled: Option<bool>,
    /// The bound action per tap slot.
    pub tap_actions: Option<Vec<SlotAction>>,
    /// The independent microphone is active.
    pub independent_mic_active: Option<bool>,
    /// The independent microphone mode.
    pub independent_mic_mode: Option<bool>,
}

fn slot_actions(map: &std::collections::BTreeMap<TouchSlotKey, u8>) -> Vec<SlotAction> {
    use rose_proto::{Gesture, Side};
    map.iter()
        .map(|(key, action)| SlotAction {
            side: if key.side == 0 { Side::Left } else { Side::Right }.into(),
            gesture: match key.gesture {
                0 => Gesture::Single,
                1 => Gesture::Double,
                2 => Gesture::Triple,
                _ => Gesture::Long,
            }
            .into(),
            action: u32::from(*action),
        })
        .collect()
}

impl From<&Values> for ValuesView {
    fn from(v: &Values) -> Self {
        Self {
            battery: v.battery.as_ref().map(|r| BatteryView::from(&r.value)),
            firmware: v.firmware.as_ref().map(|r| FirmwareView::from(&r.value)),
            noise_mode: v.noise_mode.as_ref().map(|r| r.value.into()),
            anc_level: v.anc_level.as_ref().map(|r| u32::from(r.value)),
            transparency_level: v.transparency_level.as_ref().map(|r| u32::from(r.value)),
            anc_cycle: v.anc_cycle.as_ref().map(|r| r.value.iter().map(|m| (*m).into()).collect()),
            eq_preset: v.eq_preset.as_ref().map(|r| u32::from(r.value)),
            custom_eq: v
                .custom_eq
                .as_ref()
                .map(|r| r.value.iter().map(|g| i32::from(*g)).collect()),
            bass_boost: v.bass_boost.as_ref().map(|r| u32::from(r.value)),
            game_mode: v.game_mode.as_ref().map(|r| r.value),
            multipoint: v.multipoint.as_ref().map(|r| r.value),
            audio_mode: v.audio_mode.as_ref().map(|r| u32::from(r.value)),
            touch_enabled: v.touch_enabled.as_ref().map(|r| r.value),
            touch_actions: v.touch_actions.as_ref().map(|r| slot_actions(&r.value)),
            ear_detection: v.ear_detection.as_ref().map(|r| r.value),
            prompt_volume: v.prompt_volume.as_ref().map(|r| u32::from(r.value)),
            prompt_language: v.prompt_language.as_ref().map(|r| PromptLanguageName::from(r.value)),
            find_left: v.find_left.as_ref().map(|r| r.value),
            find_right: v.find_right.as_ref().map(|r| r.value),
            gain_level: v.gain_level.as_ref().map(|r| u32::from(r.value)),
            hearing_protection: v.hearing_protection.as_ref().map(|r| u32::from(r.value)),
            hide_search: v.hide_search.as_ref().map(|r| r.value),
            spatial_audio: v.spatial_audio.as_ref().map(|r| r.value),
            spatial_mode: v.spatial_mode.as_ref().map(|r| SpatialModeName::from(r.value)),
            spatial_content: v.spatial_content.as_ref().map(|r| SpatialContentName::from(r.value)),
            ear_adaptive: v.ear_adaptive.as_ref().map(|r| r.value),
            tap_enabled: v.tap_enabled.as_ref().map(|r| r.value),
            tap_actions: v.tap_actions.as_ref().map(|r| slot_actions(&r.value)),
            independent_mic_active: v.independent_mic_active.as_ref().map(|r| r.value),
            independent_mic_mode: v.independent_mic_mode.as_ref().map(|r| r.value),
        }
    }
}

/// The connection and the device's state: the one feed TSX reads.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct Snapshot {
    /// Increases with every change.
    pub rev: u32,
    /// The platform link.
    pub link: LinkState,
    /// Why connecting failed, or the link was lost.
    pub error: Option<String>,
    /// The address of the connecting or connected device.
    pub address: Option<String>,
    /// The device's model: pass it to `Rose.model`.
    pub model_key: Option<String>,
    /// Which control transport the active connection uses (`gatt` or `spp`).
    pub transport: Option<TransportName>,
    /// The transports this host can open the device with, for reconnecting over one
    /// (`Rose.reconnect`); empty with no device.
    pub transports: Vec<TransportName>,
    /// The session's phase, once a session runs.
    pub phase: Option<DevicePhase>,
    /// What the device reported.
    pub values: ValuesView,
    /// Capabilities with a write in flight.
    pub pending: Vec<Cap>,
    /// Whether the device's connection notification is on (Android: the app is its
    /// companion); absent where the platform has none, or with no device.
    pub companion: Option<bool>,
    /// Whether the system's battery saver may freeze the app in the background, so that the
    /// connection notification stops updating (HyperOS: any 省电策略 but 无限制). Absent where
    /// the system leaves an app with a foreground service running.
    pub battery_restricted: Option<bool>,
    /// Whether OpenRose's LSPosed module is enabled (LSPosed handed the app its service), so
    /// that restarting the scope can take effect. Absent off Android.
    pub lsposed: Option<bool>,
    /// What the system makes of the connection notification when the connection prompt is on
    /// (`setConnectionPrompt`): `true` the super island and focus notification (HyperOS 3+),
    /// `false` the focus notification only (HyperOS 2). Absent where it is a plain notification.
    pub island: Option<bool>,
    /// Handoff on this host: its group and the last move; absent until it started.
    pub handoff: Option<HandoffView>,
}

/// What the platform host and handoff report, for [`Snapshot`]'s fields of the same names.
#[derive(Debug, Clone, Default)]
pub(crate) struct HostFacts {
    /// Whether this host's Bluetooth backend opens Classic SPP channels.
    pub(crate) spp: bool,
    /// Addresses whose connection notification is on (Android: a companion association);
    /// `None` where the platform has none.
    pub(crate) companions: Option<Vec<String>>,
    pub(crate) battery_restricted: Option<bool>,
    pub(crate) lsposed: Option<bool>,
    pub(crate) island: Option<bool>,
    pub(crate) handoff: Option<HandoffView>,
}

/// Handoff on this host (`docs/architecture.md` 7).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HandoffView {
    /// This host's name, as paired hosts show it.
    pub name: String,
    /// This host's key (hex), its id in the group.
    pub id: String,
    /// The other hosts of the group.
    pub peers: Vec<PeerView>,
    /// The headphone a claim moves: the one this host connected last, else the one a member
    /// holds, else the first the group knows.
    pub headphone: Option<HeadphoneView>,
    /// A claim of this host is running.
    pub claiming: bool,
    /// The last move this host took part in.
    pub last: Option<HandoffEventView>,
    /// Why handoff could not start (the network); the rest is empty then.
    pub error: Option<String>,
}

/// An app the LSPosed module is injected into (Android), as `Rose.scopeApps` lists it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ScopeApp {
    /// Its package name, which `Rose.restartScope` takes.
    pub package: String,
    /// Its name as the system shows it; none where the app cannot see the package.
    pub label: Option<String>,
}

/// How an app of the LSPosed scope came out of `Rose.restartScope` (Android).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ScopeRestarted {
    /// Its package name.
    pub package: String,
    /// `restarted` (its processes ended and the system started it again), `stopped` (ended;
    /// it starts when next needed), `notRunning` (nothing to end) or `partial` (some of its
    /// processes could not be ended).
    pub state: String,
}

/// A host of the group.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PeerView {
    pub id: String,
    pub name: String,
    /// Its sync conversation with this host is up.
    pub online: bool,
    /// It holds the audio link of [`HandoffView::headphone`].
    pub holding: bool,
}

/// The headphone handoff moves.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HeadphoneView {
    pub address: String,
    /// Pass it to `Rose.model`.
    pub model_key: String,
    /// This host holds its audio link.
    pub held_here: bool,
    /// The name of the other device that holds its audio link; `None` when this host or nobody
    /// online does.
    pub holder: Option<String>,
    /// The device that held it last, now offline: its name. Nothing can be read or changed on
    /// it until it is back, or the headphone is moved here.
    pub holder_offline: Option<String>,
    /// The session on the other device that holds it, as that device sends it; `None` when
    /// this host or nobody online holds it, the holder runs no session, or this build does not
    /// know the model.
    pub remote: Option<RemoteView>,
}

/// The session on another device of the group, for reading and for `Rose.handoffSend`.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct RemoteView {
    pub phase: DevicePhase,
    /// What the headphone reported there.
    pub values: ValuesView,
    /// Capabilities with a write in flight there.
    pub pending: Vec<Cap>,
}

impl RemoteView {
    pub fn of(state: &DeviceState) -> Self {
        Self {
            phase: state.phase.into(),
            values: ValuesView::from(&state.values),
            pending: state.pending.iter().map(|c| (*c).into()).collect(),
        }
    }
}

/// A pairing invitation (`Rose.handoffInvite`): the code and its QR matrix.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HandoffInvite {
    /// `openrose-pair:…`, what another device scans or pastes.
    pub code: String,
    /// The QR code's width in modules.
    pub size: u32,
    /// Its modules row by row, `true` dark.
    pub modules: Vec<bool>,
}

/// One move of the headphone, as this host saw it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HandoffEventView {
    /// Increases with every move, so TSX can tell a new one from the same.
    pub seq: u32,
    pub kind: HandoffKind,
    /// The other host's name (its id when it is not in the group); absent when no host held
    /// the headphone.
    pub peer: Option<String>,
    /// `in`: from the claim to the release; `in` / `failed`: this host's connect, in ms.
    pub release_ms: Option<u32>,
    pub connect_ms: Option<u32>,
    /// `restored`, and `failed` when the previous host answered: whether it has the
    /// headphone again.
    pub ok: Option<bool>,
    /// `failed`: why, for the user; `message` has the details.
    pub failure: Option<HandoffFailure>,
    /// `failed`: what went wrong, in English.
    pub message: Option<String>,
}

/// One device a scan found.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ScanDevice {
    /// The platform address; pass it to `Rose.connect`.
    pub address: String,
    /// The advertised or cached name.
    pub name: Option<String>,
    /// Signal strength in dBm; absent for cached devices.
    pub rssi: Option<i32>,
    /// Advertising now, or known from the system's cache.
    pub seen_via: SeenVia,
    /// The model, when the device identifies as one: pass it to `Rose.model`.
    pub model_key: Option<String>,
}

/// The scan state.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct ScanView {
    /// Increases with every change.
    pub rev: u32,
    /// A scan is running.
    pub scanning: bool,
    /// How many scans have finished.
    pub scans: u32,
    /// The devices of the last finished scan; identified models first.
    pub devices: Vec<ScanDevice>,
    /// Why the last scan failed.
    pub error: Option<String>,
}

/// Current wall-clock time in Unix epoch milliseconds.
pub(crate) fn now_wall_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

/// One line of the raw protocol log.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LogLine {
    /// Position in the log, from 1; the list key.
    pub seq: u32,
    /// Milliseconds since the current connection session started; absent for events before any session.
    pub at_ms: Option<u32>,
    /// Wall-clock timestamp in Unix epoch milliseconds.
    pub wall_ms: f64,
    /// What the line is.
    pub kind: LogKind,
    /// The bytes, lowercase hex; empty for non-frame lines.
    pub hex: String,
    /// Decoded summary (for TX/RX) or event details (for undecoded, link, remote, handoff).
    pub note: Option<String>,
    /// True on the line that marks the start of a new connection or reconnect session.
    pub session_start: Option<bool>,
}

/// The raw log, newest first.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct LogView {
    /// Increases with every line or clear.
    pub rev: u32,
    /// How many lines have been logged since the last clear.
    pub total: u32,
    /// The latest lines, newest first.
    pub lines: Vec<LogLine>,
}

impl LogLine {
    /// Converts a session log entry; `start` is the session's start for the relative time.
    pub fn of(seq: u32, start: Instant, wall_ms: f64, entry: &LogEntry) -> Self {
        let at_ms = |at: &Instant| {
            Some(u32::try_from(at.saturating_duration_since(start).as_millis()).unwrap_or(u32::MAX))
        };
        match entry {
            LogEntry::Tx { at, frame, summary } => Self {
                seq,
                at_ms: at_ms(at),
                wall_ms,
                kind: LogKind::Tx,
                hex: hex(frame),
                note: summary.clone(),
                session_start: None,
            },
            LogEntry::Rx { at, chunk, summary } => Self {
                seq,
                at_ms: at_ms(at),
                wall_ms,
                kind: LogKind::Rx,
                hex: hex(chunk),
                note: summary.clone(),
                session_start: None,
            },
            LogEntry::Undecoded { at, event } => {
                let (raw, note) = match event {
                    rose_proto::Event::Unknown { key, raw } => {
                        (raw.as_slice(), format!("unknown record, key {}", hex(key)))
                    }
                    rose_proto::Event::Malformed { raw, reason } => {
                        (raw.as_slice(), format!("malformed: {reason}"))
                    }
                    other => (&[][..], format!("{other:?}")),
                };
                Self {
                    seq,
                    at_ms: at_ms(at),
                    wall_ms,
                    kind: LogKind::Undecoded,
                    hex: hex(raw),
                    note: Some(note),
                    session_start: None,
                }
            }
        }
    }

    /// A line of another device's log, sent back with a remote write.
    pub fn of_record(seq: u32, record: &rose_handoff::LogRecord) -> Self {
        let kind = match record.kind {
            rose_handoff::LogKind::Tx => LogKind::Tx,
            rose_handoff::LogKind::Rx => LogKind::Rx,
            rose_handoff::LogKind::Undecoded => LogKind::Undecoded,
        };
        let rose_handoff::LogRecord { at_ms, hex, note, .. } = record.clone();
        Self {
            seq,
            at_ms: Some(at_ms),
            wall_ms: now_wall_ms(),
            kind,
            hex,
            note,
            session_start: None,
        }
    }

    /// This line for another device's remote write; `None` for non-frame lines.
    pub fn record(&self) -> Option<rose_handoff::LogRecord> {
        let kind = match self.kind {
            LogKind::Tx => rose_handoff::LogKind::Tx,
            LogKind::Rx => rose_handoff::LogKind::Rx,
            LogKind::Undecoded => rose_handoff::LogKind::Undecoded,
            LogKind::Remote | LogKind::Link | LogKind::Handoff => return None,
        };
        let Self { at_ms, hex, note, .. } = self.clone();
        Some(rose_handoff::LogRecord { kind, at_ms: at_ms.unwrap_or(0), hex, note })
    }
}

/// What a scan result's model looks like to TSX.
pub fn scan_model_key(spec: Option<&ModelSpec>) -> Option<String> {
    spec.map(model_key)
}

/// `Source` of a scanned device as TSX names it.
pub fn seen_via(source: rose_platform::Source) -> SeenVia {
    match source {
        rose_platform::Source::Advertisement => SeenVia::Advertisement,
        rose_platform::Source::Cache => SeenVia::Cache,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn i5() -> &'static ModelSpec {
        rose_proto::models::by_key("EARFREE_I5", None).unwrap()
    }

    #[test]
    fn i5_model_view_is_driven_by_the_spec() {
        let view = ModelView::of(i5());
        assert_eq!(view.key, "EARFREE_I5");
        assert_eq!(view.family, FamilyName::Zt);
        assert!(view.capabilities.contains(&Cap::AudioMode));
        assert!(!view.capabilities.contains(&Cap::CustomEq));
        assert_eq!(view.anc_levels, [1, 3, 5]);
        assert_eq!(view.eq_presets.len(), 4);
        assert_eq!(view.touch_slots.len(), 8);
    }

    #[test]
    fn branch_models_have_keys_that_resolve() {
        let branched = rose_proto::models::MODELS.iter().find(|m| m.branch.is_some()).unwrap();
        let key = model_key(branched);
        assert!(key.contains('#'));
        assert_eq!(
            model_by_key(&key).map(|m| (m.id, m.branch)),
            Some((branched.id, branched.branch))
        );
        assert!(model_by_key("NOPE").is_none());
    }

    #[test]
    fn battery_slots_keep_unavailable_apart_from_zero() {
        let at = Instant::now();
        let cell = |value| Some(rose_session::Reported { value, at });
        let battery = Battery {
            left: cell(BatteryCell {
                raw: 0,
                percent: Some(0),
                charging: Some(false),
                in_case: None,
            }),
            right: cell(BatteryCell {
                raw: 0xFF,
                percent: None,
                charging: Some(false),
                in_case: None,
            }),
            case: None,
        };
        let view = BatteryView::from(&battery);
        assert_eq!(view.left.as_ref().unwrap().percent, Some(0));
        assert_eq!(view.right.as_ref().unwrap().percent, None);
        assert!(view.case.is_none());
    }

    #[test]
    fn log_lines_are_hex_with_relative_time() {
        let start = Instant::now();
        let line = LogLine::of(
            7,
            start,
            1_700_000_000_040.0,
            &LogEntry::Rx {
                at: start + std::time::Duration::from_millis(40),
                chunk: vec![0x09, 0xff],
                summary: Some("NoiseMode(Anc)".to_owned()),
            },
        );
        assert_eq!(
            (line.seq, line.at_ms, line.kind, line.hex.as_str(), line.note.as_deref()),
            (7, Some(40), LogKind::Rx, "09ff", Some("NoiseMode(Anc)"))
        );
        let unknown = LogLine::of(
            8,
            start,
            1_700_000_000_050.0,
            &LogEntry::Undecoded {
                at: start,
                event: rose_proto::Event::Unknown { key: vec![1, 2], raw: vec![1, 2, 3] },
            },
        );
        assert_eq!(unknown.hex, "010203");
        assert!(unknown.note.unwrap().contains("0102"));
    }
}
