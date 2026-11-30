//! OpenRose's NSH module.
//!
//! The headphone session lives here, in Rust: scan, connect, the live device
//! state, typed commands with their write outcomes, the raw protocol log and
//! the verification level of every capability. TSX imports [`Rose`] from
//! `openrose` and listens to three feeds that Rust pushes (`Rose.onState`,
//! `Rose.onScan`, `Rose.onLog`: no polling), reading the current value with
//! `snapshot`, `scanResults` and `log`. Changes are asked for through `scan`, `connect`, `disconnect`, `send` and `refresh`.

mod command;
mod hub;
mod names;
mod validation;
mod view;

use std::time::Duration;

use nsh_core::prelude::*;

pub use command::{CommandArg, CommandKind};
pub use hub::WriteReport;
pub use names::{
    BatterySlotName, Cap, DevicePhase, EarTypeName, FamilyName, FindTargetName, GestureName,
    LinkState, LogKind, NoiseModeName, PromptLanguageName, SeenVia, SideName, SpatialContentName,
    SpatialModeName, ValidationLevel, WriteResult,
};
pub use view::{
    BatteryView, CellView, FirmwareView, LogLine, LogView, ModelView, OptionView, ScanDevice,
    ScanView, SlotAction, SlotView, Snapshot, ThresholdView, ValidationView, ValuesView,
};

/// What TSX imports from `openrose`.
#[native_module("openrose")]
fn native(registry: &mut Registry) {
    registry.module::<Rose>();
}

/// How long a scan listens when TSX gives no duration.
const DEFAULT_SCAN_MS: u32 = 6000;

/// The headphone session: scan, connect, live state, commands and diagnostics.
#[module]
pub struct Rose;

#[module]
impl Rose {
    /// The version of this module's API; it grows when members are added.
    pub fn api_version() -> u32 {
        1
    }

    /// What the registry says about a model: capabilities, options and verification levels.
    /// Absent for an unknown key. Keys come from `Snapshot.modelKey` and `ScanDevice.modelKey`.
    pub fn model(key: String) -> Option<ModelView> {
        view::model_by_key(&key).map(ModelView::of)
    }

    /// The connection and the device's reported state right now.
    pub fn snapshot() -> Snapshot {
        hub::hub().snapshot()
    }

    /// The last scan's devices and whether a scan is running, right now.
    pub fn scan_results() -> ScanView {
        hub::hub().scan_view()
    }

    /// The raw protocol log of the current session, newest line first, right now.
    pub fn log() -> LogView {
        hub::hub().log_view()
    }

    /// Calls `listener` with the new snapshot after every change of the connection or the
    /// device's state, pushed by Rust. Read `snapshot` after listening: changes before the
    /// listener was added are not replayed. Stops with the returned function or with the
    /// component that listened.
    pub fn on_state(#[args(snapshot)] listener: Callback<Snapshot>) -> Stop {
        hub::listen_state(listener)
    }

    /// Calls `listener` whenever a scan starts or ends. Read `scanResults` after listening.
    pub fn on_scan(#[args(scan)] listener: Callback<ScanView>) -> Stop {
        hub::listen_scan(listener)
    }

    /// Calls `listener` with the log after every logged line. Read `log` after listening.
    pub fn on_log(#[args(log)] listener: Callback<LogView>) -> Stop {
        hub::listen_log(listener)
    }

    /// Scans for ROSE headphones for `durationMs` (6000 when left out). Resolves when the scan
    /// ended; the devices arrive through `scanResults`. A scan that is already running is not
    /// started again.
    pub async fn scan(duration_ms: Option<u32>) {
        let duration = Duration::from_millis(u64::from(duration_ms.unwrap_or(DEFAULT_SCAN_MS)));
        hub::hub().scan(duration).await;
    }

    /// Connects to a device of the last scan and starts the session on it. Rejects with the
    /// reason when the device is unknown, unidentified or cannot be reached; `state` carries
    /// the same failure.
    pub async fn connect(address: String) -> Result<(), String> {
        hub::hub().connect(address).await
    }

    /// Ends the session and disconnects the device. Does nothing when none is connected.
    pub async fn disconnect() {
        hub::hub().disconnect().await;
    }

    /// Sends one command and resolves with how it ended: the device's report confirmed it,
    /// contradicted it, or never answered; or why nothing was written. While it runs, `state`
    /// lists the capability in `pending`.
    pub async fn send(command: CommandArg) -> WriteReport {
        hub::hub().send(command).await
    }

    /// Asks the device to report `capabilities` again. Resolves when the queries are written,
    /// not when the device answered; the answers arrive through `state`.
    pub async fn refresh(capabilities: Vec<Cap>) -> Result<(), String> {
        hub::hub().refresh(capabilities).await
    }
}
