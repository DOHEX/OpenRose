//! OpenRose's NSH module.
//!
//! The headphone session lives here, in Rust: scan, connect, the live device
//! state, typed commands with their write outcomes and the raw protocol log.
//! TSX imports [`Rose`] from
//! `openrose` and listens to three feeds that Rust pushes (`Rose.onState`,
//! `Rose.onScan`, `Rose.onLog`: no polling), reading the current value with
//! `snapshot`, `scanResults` and `log`. Changes are asked for through `scan`, `connect`, `disconnect`, `send`,
//! `refresh`, `setCompanion`, `openBatterySettings` and `setLanguage`.
//!
//! The calls run on the hub's own runtime (see `hub`), so a session started from one
//! screen outlives it. On Android, `android` connects the hub to the Java host: the
//! foreground service, the notifications, the companion association and the battery saver.

#[cfg(target_os = "android")]
mod android;
mod case_battery;
mod command;
mod connection;
mod handoff;
mod hub;
mod names;
mod view;

use std::time::Duration;

use nsh_core::prelude::*;

pub use command::{CommandArg, CommandKind};
pub use hub::WriteReport;
pub use names::{
    BatterySlotName, Cap, DevicePhase, EarTypeName, FamilyName, FindTargetName, GestureName,
    HandoffFailure, HandoffKind, LinkState, LogKind, NoiseModeName, PromptLanguageName, SeenVia,
    SideName, SpatialContentName, SpatialModeName, TransportName, WriteResult,
};
pub use view::{
    BatteryView, CellView, FirmwareView, HandoffEventView, HandoffInvite, HandoffView,
    HeadphoneView, LogLine, LogView, ModelView, OptionView, PeerView, RemoteView, ScanDevice,
    ScanView, ScopeApp, ScopeRestarted, SlotAction, SlotView, Snapshot, ThresholdView, ValuesView,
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
        13
    }

    /// What the model table says about a model: capabilities and options.
    /// Absent for an unknown key. Keys come from `Snapshot.modelKey` and `ScanDevice.modelKey`.
    pub fn model(key: String) -> Option<ModelView> {
        view::model_by_key(&key).map(ModelView::of)
    }

    /// Every registered model, in table order: for tools that show each model's screens.
    pub fn models() -> Vec<ModelView> {
        rose_proto::models::MODELS.iter().map(ModelView::of).collect()
    }

    /// The capability `command` changes: the unit of pending state, write outcomes and
    /// problem reports. Rejects a command that lacks a field its kind needs.
    pub fn capability_of(command: CommandArg) -> Result<Cap, String> {
        command.to_command().map(|c| rose_session::capability_of(&c).into())
    }

    /// The connection and the device's reported state right now.
    pub fn snapshot() -> Snapshot {
        hub::hub().snapshot()
    }

    /// The last scan's devices and whether a scan is running, right now.
    pub fn scan_results() -> ScanView {
        hub::hub().scan_view()
    }

    /// The raw protocol log, newest line first, right now.
    pub fn log() -> LogView {
        hub::hub().log_view()
    }

    /// Clears the diagnostic log buffer and resets its counter.
    pub fn clear_log() {
        hub::hub().clear_log();
    }

    /// Calls `listener` with the new snapshot after every change of the connection or the
    /// device's state, pushed by Rust. Read `snapshot` after listening: changes before the
    /// listener was added are not replayed. The values arrive while this surface runs
    /// `follow`. Stops with the returned function or with the component that listened.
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

    /// Delivers the three feeds (`onState`, `onScan`, `onLog`) to this surface's listeners,
    /// for as long as the surface runs: call it once per surface, after listening, and do not
    /// wait for it. A second call on the same surface resolves at once. On the desktop the
    /// first call also starts handoff (`state().handoff`), with its state in the app's data
    /// directory.
    pub async fn follow() {
        #[cfg(not(target_os = "android"))]
        if let Some(dir) = data_dir() {
            case_battery::init(&dir);
            handoff::start(dir, handoff::desktop_name());
        }
        hub::follow().await;
    }

    /// Scans for ROSE headphones for `durationMs` (6000 when left out). Resolves when the scan
    /// ended; the devices arrive through `scanResults`. A scan that is already running is not
    /// started again.
    pub async fn scan(duration_ms: Option<u32>) {
        let duration = Duration::from_millis(u64::from(duration_ms.unwrap_or(DEFAULT_SCAN_MS)));
        let hub = hub::hub();
        match hub::nearby_devices_permission().await {
            Ok(()) => {
                let _ = hub.run(hub.scan(duration)).await;
            }
            Err(reason) => hub.scan_refused(reason),
        }
    }

    /// Connects to a device of the last scan and starts the session on it. Rejects with the
    /// reason when the device is unknown, unidentified or cannot be reached; `state` carries
    /// the same failure.
    pub async fn connect(address: String) -> Result<(), String> {
        hub::nearby_devices_permission().await?;
        #[cfg(target_os = "android")]
        let _ = android::notification_permission().await;
        let hub = hub::hub();
        hub.run(hub.connect(address)).await.unwrap_or_else(|e| Err(format!("connect task: {e}")))
    }

    /// Connects to the device again over `transport` only, one of `state().transports`, even
    /// while connected to it: the diagnostics page's reconnect over BLE or SPP. The raw log
    /// keeps how it went; `state` carries a failure as `connect` does.
    pub async fn reconnect(address: String, transport: TransportName) -> Result<(), String> {
        hub::nearby_devices_permission().await?;
        let transport = match transport {
            TransportName::Gatt => rose_platform::ControlTransport::Gatt,
            TransportName::Spp => rose_platform::ControlTransport::Spp,
        };
        let hub = hub::hub();
        hub.run(hub.reconnect(address, transport))
            .await
            .unwrap_or_else(|e| Err(format!("reconnect task: {e}")))
    }

    /// Ends the session and disconnects the device. Does nothing when none is connected.
    pub async fn disconnect() {
        let hub = hub::hub();
        let _ = hub.run(hub.disconnect()).await;
    }

    /// Sends one command and resolves with how it ended: the device's report confirmed it,
    /// contradicted it, or never answered; written, for a command the device never reports
    /// (find device); or why nothing was written. While it runs, `state` lists the capability
    /// in `pending`.
    pub async fn send(command: CommandArg) -> WriteReport {
        let hub = hub::hub();
        hub.run(hub.send(command)).await.unwrap_or_else(|e| {
            WriteReport::failed(WriteResult::Transport, format!("send task: {e}"))
        })
    }

    /// Asks the device to report again every capability it reports on request. Resolves when
    /// the queries are written, not when the device answered; the answers arrive through `state`.
    pub async fn refresh() -> Result<(), String> {
        let hub = hub::hub();
        hub.run(hub.refresh()).await.unwrap_or_else(|e| Err(format!("refresh task: {e}")))
    }

    /// Turns the connection notification of the current device on or off. On Android
    /// that is the app's companion association: turning it on asks for the notification
    /// permission, then shows the system's confirmation, and `state().companion` follows
    /// once the system answers. Rejects where the platform has no such notification, and
    /// with no device.
    pub async fn set_companion(on: bool) -> Result<(), String> {
        let snapshot = hub::hub().snapshot();
        let address = snapshot.address.ok_or("no device")?;
        #[cfg(target_os = "android")]
        {
            if on {
                android::notification_permission().await?;
            }
            let name = snapshot
                .model_key
                .as_deref()
                .and_then(view::model_by_key)
                .map_or_else(String::new, |m| m.display_name.to_owned());
            android::set_companion(&address, snapshot.model_key.as_deref(), &name, on)
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (address, on);
            Err("connection notifications are an Android feature".to_owned())
        }
    }

    /// Opens the system's battery settings of this app, where the user lets it run in the
    /// background (`state().batteryRestricted` follows when they come back). Rejects where
    /// the platform has none.
    pub fn open_battery_settings() -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            android::open_battery_settings()
        }
        #[cfg(not(target_os = "android"))]
        {
            Err("battery settings are an Android feature".to_owned())
        }
    }

    /// The language the user picked in the app (a BCP 47 tag, such as `zh`): what the
    /// platform shows outside the app's screens follows it (Android: the notifications). Does
    /// nothing where nothing does.
    pub fn set_language(language: String) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            android::set_language(&language)
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = language;
            Ok(())
        }
    }

    /// The connection prompt the user picked (Android): `on` pops the connection notification
    /// up, as a focus notification / super island where `state().island` says the system has
    /// them, and the island stays `island_timeout` seconds; off, the notification stays quiet
    /// in the shade. Does nothing elsewhere.
    pub fn set_connection_prompt(on: bool, island_timeout: u32) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            android::set_prompt(on, island_timeout)
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (on, island_timeout);
            Ok(())
        }
    }

    /// The devices (addresses) whose 关闭 on HyperOS's screens, the device center and the
    /// headset settings page, stands for wind (Android, while the LSPosed module disguises
    /// them, docs/architecture.md 5.2): picking it there sets wind, and wind reads as 关闭
    /// there. Every other known device keeps 关闭 as normal. Does nothing elsewhere.
    pub fn set_off_as_wind(addresses: Vec<String>) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            android::set_off_as_wind(&addresses)
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = addresses;
            Ok(())
        }
    }

    /// The apps the LSPosed module is injected into (Android): LSPosed's scope while the
    /// module is enabled, else the module's own list. Rejects elsewhere.
    pub fn scope_apps() -> Result<Vec<ScopeApp>, String> {
        #[cfg(target_os = "android")]
        {
            android::scope_apps()
        }
        #[cfg(not(target_os = "android"))]
        {
            Err("the LSPosed scope is an Android feature".to_owned())
        }
    }

    /// Restarts these apps of the LSPosed scope (Android) so they load the module again: their
    /// processes are killed as root and the system starts them again; resolves how each came
    /// out. Rejects with `nosu` when there is no su to run (no root, or a root that hides it
    /// from apps it has not granted), `denied` when su refused or did not answer, the reason
    /// otherwise, and elsewhere.
    pub async fn restart_scope(packages: Vec<String>) -> Result<Vec<ScopeRestarted>, String> {
        #[cfg(target_os = "android")]
        {
            let hub = hub::hub();
            hub.run(async move {
                tokio::task::spawn_blocking(move || android::restart_scope(&packages))
                    .await
                    .unwrap_or_else(|e| Err(format!("restart task: {e}")))
            })
            .await
            .unwrap_or_else(|e| Err(format!("restart task: {e}")))
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = packages;
            Err("the LSPosed scope is an Android feature".to_owned())
        }
    }

    /// Handoff: a pairing code for another device of the user to scan or paste
    /// (`openrose-pair:…`), with its QR matrix. Valid 10 minutes, for one device.
    pub async fn handoff_invite() -> Result<HandoffInvite, String> {
        hub::nearby_devices_permission().await?;
        #[cfg(target_os = "android")]
        let _ = android::notification_permission().await;
        let hub = hub::hub();
        hub.run(handoff::invite()).await.unwrap_or_else(|e| Err(format!("invite task: {e}")))
    }

    /// Handoff: pairs with the device whose pairing code this is. Both devices are in the
    /// group afterwards (`state().handoff.peers`).
    pub async fn handoff_pair(code: String) -> Result<PeerView, String> {
        hub::nearby_devices_permission().await?;
        #[cfg(target_os = "android")]
        let _ = android::notification_permission().await;
        let hub = hub::hub();
        hub.run(handoff::pair(code)).await.unwrap_or_else(|e| Err(format!("pair task: {e}")))
    }

    /// Handoff: removes a device from this device's group.
    pub async fn handoff_forget(id: String) -> Result<(), String> {
        let hub = hub::hub();
        hub.run(handoff::forget(id)).await.unwrap_or_else(|e| Err(format!("forget task: {e}")))
    }

    /// Handoff: moves the headphone (`state().handoff.headphone`) to this device: the device
    /// holding it releases it, then this one connects. Resolves when the move ended; how it
    /// went is `state().handoff.last` too. Rejects with the reason.
    pub async fn handoff_claim() -> Result<(), String> {
        hub::nearby_devices_permission().await?;
        #[cfg(target_os = "android")]
        let _ = android::notification_permission().await;
        let hub = hub::hub();
        hub.run(handoff::claim()).await.unwrap_or_else(|e| Err(format!("claim task: {e}")))
    }

    /// Handoff: has the device holding the headphone (`state().handoff.headphone.remote`) run
    /// `command` in its session, and resolves with how it ended there, with that device's log
    /// lines of the write (`log`). Only noise control (mode, ANC and transparency levels), sound
    /// effects (EQ preset, bass boost, spatial audio, game mode) and find device go to another
    /// device; anything else resolves `invalid`. `switching` while that device moves the
    /// headphone, `offline` when no online device holds it, `outdated` when its OpenRose has
    /// no remote control, `unconfirmed` when it did not answer within 10 s.
    pub async fn handoff_send(command: CommandArg) -> WriteReport {
        let hub = hub::hub();
        hub.run(handoff::send(command)).await.unwrap_or_else(|e| {
            WriteReport::failed(WriteResult::Transport, format!("send task: {e}"))
        })
    }
}
