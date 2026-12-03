//! Windows Classic audio link management via WASAPI (`IMMDeviceEnumerator`),
//! `DeviceTopology`, and `IKsControl` (`KSPROPSETID_BtAudio`).
//!
//! - `audio_connected`: inspects active WASAPI audio endpoints whose connected
//!   hardware topology node carries the target Bluetooth MAC, naturally
//!   excluding pure SPP RFCOMM channels.
//! - `connect_audio` / `disconnect_audio`: sends `KSPROPERTY_ONESHOT_RECONNECT`
//!   (id 0) / `KSPROPERTY_ONESHOT_DISCONNECT` (id 1) via `IKsControl::KsProperty`
//!   on the Bluetooth audio topology hardware device (`[待验证]` on Windows hardware).
//! - `watch_audio_changes`: registers an `IMMNotificationClient` on a dedicated
//!   COM thread and emits `AudioChange` whenever a Bluetooth audio endpoint's
//!   state changes or endpoints are added/removed.

use std::ffi::c_void;
use std::ptr;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use rose_session::Mac;
use tokio::sync::broadcast;
use windows::Win32::Devices::Properties::DEVPKEY_Device_InstanceId;
use windows::Win32::Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE};
use windows::Win32::Media::Audio::{
    DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED, EDataFlow, ERole,
    IDeviceTopology, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, eAll, eRender,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSPROPERTY_TYPE_GET,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows_core::{GUID, PCWSTR, PWSTR, implement};

use crate::matching::extract_mac_from_id;
use crate::{AudioChange, Error, Result};

const AUDIO_CONNECT_TIMEOUT: Duration = Duration::from_secs(25);
const AUDIO_DISCONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const AUDIO_POLL: Duration = Duration::from_millis(150);

/// `KSPROPSETID_BtAudio` (`{7FA06C40-B8F6-4C7E-8556-E8C33A12E54D}`).
const KSPROPSETID_BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
const KSPROPERTY_ONESHOT_RECONNECT: u32 = 0;
const KSPROPERTY_ONESHOT_DISCONNECT: u32 = 1;

/// Initializes COM on the current thread for the guard's lifetime.
pub(super) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub(super) fn init() -> Self {
        // SAFETY: standard COM thread initialization.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let should_uninit = hr.is_ok();
        // `RPC_E_CHANGED_MODE` means COM is already initialized on this thread (e.g. STA).
        debug_assert!(hr.is_ok() || hr == RPC_E_CHANGED_MODE);
        Self { should_uninit }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: balanced with `CoInitializeEx` returning success on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn pwstr_to_string(ptr: PWSTR) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: COM allocated a null-terminated UTF-16 string; we free it right after copying.
    let s = unsafe { ptr.to_string().ok() };
    unsafe { CoTaskMemFree(Some(ptr.0.cast::<c_void>())) };
    s
}

fn create_enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: `MMDeviceEnumerator` is a standard Windows CoreAudio COM class.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .map_err(|e| Error::Bluetooth(format!("MMDeviceEnumerator: {e}")))
}

fn device_instance_id(dev: &IMMDevice) -> Option<String> {
    let key = PROPERTYKEY {
        fmtid: DEVPKEY_Device_InstanceId.fmtid,
        pid: DEVPKEY_Device_InstanceId.pid,
    };
    // SAFETY: reading a string property from a valid `IMMDevice` property store.
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        let prop = store.GetValue(&key).ok()?;
        let s = prop.to_string();
        (!s.is_empty()).then_some(s)
    }
}

/// Walks an audio endpoint's `IDeviceTopology` to its connected hardware adapter
/// device (e.g. `BTHENUM\...` / `BTHHFENUM\...`) and returns `(hardware_device, mac)`.
fn hardware_bt_device(
    enumerator: &IMMDeviceEnumerator,
    endpoint: &IMMDevice,
) -> Option<(IMMDevice, Mac)> {
    // First check the endpoint's own instance ID just in case it already embeds the MAC.
    if let Some(id) = device_instance_id(endpoint)
        && let Some(mac) = extract_mac_from_id(&id)
    {
        return Some((endpoint.clone(), mac));
    }

    // SAFETY: traversing WASAPI `IDeviceTopology` -> `IConnector` -> connected device ID.
    let hw_id = unsafe {
        let topo: IDeviceTopology = endpoint.Activate(CLSCTX_ALL, None).ok()?;
        let conn = topo.GetConnector(0).ok()?;
        let connected = conn.GetConnectedTo().ok()?;
        let raw = connected.GetDeviceIdConnectedTo().ok()?;
        pwstr_to_string(raw)?
    };
    let wide: Vec<u16> = hw_id.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is null-terminated UTF-16.
    let hw_dev = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())).ok()? };
    let instance_id = device_instance_id(&hw_dev)?;
    let mac = extract_mac_from_id(&instance_id)?;
    Some((hw_dev, mac))
}

fn enumerate_matching_endpoints(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    state_mask: DEVICE_STATE,
    mac: Mac,
) -> Result<Vec<(IMMDevice, IMMDevice)>> {
    // SAFETY: enumerating WASAPI endpoints with valid flow and state mask.
    let collection = unsafe { enumerator.EnumAudioEndpoints(flow, state_mask) }
        .map_err(|e| Error::Bluetooth(format!("EnumAudioEndpoints: {e}")))?;
    let count = unsafe { collection.GetCount() }
        .map_err(|e| Error::Bluetooth(format!("IMMDeviceCollection::GetCount: {e}")))?;
    let mut matches = Vec::new();
    for i in 0..count {
        let Ok(ep) = (unsafe { collection.Item(i) }) else {
            continue;
        };
        if let Some((hw, found_mac)) = hardware_bt_device(enumerator, &ep)
            && found_mac == mac
        {
            matches.push((ep, hw));
        }
    }
    Ok(matches)
}

fn is_audio_connected_sync(mac: Mac) -> Result<bool> {
    let _com = ComGuard::init();
    let enumerator = create_enumerator()?;
    let active = enumerate_matching_endpoints(&enumerator, eAll, DEVICE_STATE_ACTIVE, mac)?;
    Ok(!active.is_empty())
}

pub(super) fn find_active_render_endpoint_id(mac: Mac) -> Option<String> {
    let _com = ComGuard::init();
    let enumerator = create_enumerator().ok()?;
    let active =
        enumerate_matching_endpoints(&enumerator, eRender, DEVICE_STATE_ACTIVE, mac).ok()?;
    let (ep, _) = active.into_iter().next()?;
    // SAFETY: `IMMDevice::GetId` returns a CoTaskMem-allocated UTF-16 string.
    let raw = unsafe { ep.GetId().ok()? };
    pwstr_to_string(raw)
}

fn send_bt_ks_property(hw_dev: &IMMDevice, property_id: u32) -> Result<()> {
    // SAFETY: activating `IKsControl` on the Bluetooth audio topology hardware device.
    let ks: IKsControl = unsafe { hw_dev.Activate(CLSCTX_ALL, None) }
        .map_err(|e| Error::Bluetooth(format!("activate IKsControl: {e}")))?;
    let prop = KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 {
                Set: KSPROPSETID_BT_AUDIO,
                Id: property_id,
                Flags: KSPROPERTY_TYPE_GET,
            },
        },
    };
    let mut returned: u32 = 0;
    // SAFETY: `KSPROPSETID_BtAudio` oneshot properties take a zero-byte data buffer.
    unsafe {
        ks.KsProperty(
            &prop,
            size_of::<KSIDENTIFIER>() as u32,
            ptr::null_mut(),
            0,
            &mut returned,
        )
    }
    .map_err(|e| Error::Bluetooth(format!("KsProperty(BtAudio id={property_id}): {e}")))
}

pub(super) async fn audio_connected(mac: Mac) -> Result<bool> {
    tokio::task::spawn_blocking(move || is_audio_connected_sync(mac))
        .await
        .map_err(|e| Error::Bluetooth(format!("audio_connected task: {e}")))?
}

pub(super) async fn connect_audio(mac: Mac) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        let _com = ComGuard::init();
        let enumerator = create_enumerator()?;
        if !enumerate_matching_endpoints(&enumerator, eAll, DEVICE_STATE_ACTIVE, mac)?.is_empty() {
            return Ok(());
        }
        let candidates = enumerate_matching_endpoints(
            &enumerator,
            eRender,
            DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0),
            mac,
        )?;
        let candidates = if candidates.is_empty() {
            enumerate_matching_endpoints(
                &enumerator,
                eAll,
                DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0),
                mac,
            )?
        } else {
            candidates
        };
        if candidates.is_empty() {
            return Err(Error::DeviceNotFound(format!(
                "no Bluetooth audio endpoint found for {mac}"
            )));
        }
        let mut last_err = None;
        let mut sent = false;
        for (_, hw) in &candidates {
            match send_bt_ks_property(hw, KSPROPERTY_ONESHOT_RECONNECT) {
                Ok(()) => sent = true,
                Err(e) => last_err = Some(e),
            }
        }
        if !sent {
            return Err(last_err.unwrap_or_else(|| {
                Error::Bluetooth(format!("failed to trigger reconnect for {mac}"))
            }));
        }

        let deadline = Instant::now() + AUDIO_CONNECT_TIMEOUT;
        loop {
            if !enumerate_matching_endpoints(&enumerator, eAll, DEVICE_STATE_ACTIVE, mac)?
                .is_empty()
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout("waiting for Windows Bluetooth audio link"));
            }
            std::thread::sleep(AUDIO_POLL);
        }
    })
    .await
    .map_err(|e| Error::Bluetooth(format!("connect_audio task: {e}")))?
}

pub(super) async fn disconnect_audio(mac: Mac) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        let _com = ComGuard::init();
        let enumerator = create_enumerator()?;
        let active = enumerate_matching_endpoints(&enumerator, eAll, DEVICE_STATE_ACTIVE, mac)?;
        if active.is_empty() {
            return Ok(());
        }
        let mut last_err = None;
        let mut sent = false;
        for (_, hw) in &active {
            match send_bt_ks_property(hw, KSPROPERTY_ONESHOT_DISCONNECT) {
                Ok(()) => sent = true,
                Err(e) => last_err = Some(e),
            }
        }
        if !sent {
            return Err(last_err.unwrap_or_else(|| {
                Error::Bluetooth(format!("failed to trigger disconnect for {mac}"))
            }));
        }

        let deadline = Instant::now() + AUDIO_DISCONNECT_TIMEOUT;
        loop {
            if enumerate_matching_endpoints(&enumerator, eAll, DEVICE_STATE_ACTIVE, mac)?
                .is_empty()
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout("waiting for Windows Bluetooth audio disconnect"));
            }
            std::thread::sleep(AUDIO_POLL);
        }
    })
    .await
    .map_err(|e| Error::Bluetooth(format!("disconnect_audio task: {e}")))?
}

// ---------------------------------------------------------------- notifications

#[implement(IMMNotificationClient)]
struct EndpointWatcher {
    tx: broadcast::Sender<AudioChange>,
}

impl EndpointWatcher {
    fn notify_endpoint(&self, device_id: &PCWSTR) {
        if device_id.is_null() {
            return;
        }
        let _com = ComGuard::init();
        let Ok(enumerator) = create_enumerator() else {
            return;
        };
        // SAFETY: `device_id` is a valid null-terminated UTF-16 string for the callback duration.
        let Ok(ep) = (unsafe { enumerator.GetDevice(*device_id) }) else {
            return;
        };
        if let Some((_, mac)) = hardware_bt_device(&enumerator, &ep) {
            let _ = self.tx.send(AudioChange { mac });
        }
    }
}

impl IMMNotificationClient_Impl for EndpointWatcher_Impl {
    fn OnDeviceStateChanged(
        &self,
        pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows_core::Result<()> {
        self.notify_endpoint(pwstrdeviceid);
        Ok(())
    }

    fn OnDeviceAdded(&self, pwstrdeviceid: &PCWSTR) -> windows_core::Result<()> {
        self.notify_endpoint(pwstrdeviceid);
        Ok(())
    }

    fn OnDeviceRemoved(&self, pwstrdeviceid: &PCWSTR) -> windows_core::Result<()> {
        self.notify_endpoint(pwstrdeviceid);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        _role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows_core::Result<()> {
        Ok(())
    }
}

pub(super) fn watch_audio_changes(tx: broadcast::Sender<AudioChange>) -> Result<()> {
    let (ready_tx, ready_rx) = std_mpsc::channel::<Result<()>>();
    std::thread::Builder::new()
        .name("win-audio-watch".into())
        .spawn(move || {
            let _com = ComGuard::init();
            let enumerator = match create_enumerator() {
                Ok(e) => e,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let client: IMMNotificationClient = EndpointWatcher { tx }.into();
            // SAFETY: keeping `enumerator` and `client` alive on this MTA thread.
            if let Err(e) = unsafe { enumerator.RegisterEndpointNotificationCallback(&client) } {
                let _ = ready_tx.send(Err(Error::Bluetooth(format!(
                    "RegisterEndpointNotificationCallback: {e}"
                ))));
                return;
            }
            let _ = ready_tx.send(Ok(()));
            // Keep the COM apartment and notification registration alive for the process.
            loop {
                std::thread::park();
            }
        })
        .map_err(|e| Error::Bluetooth(format!("spawn audio watcher: {e}")))?;

    ready_rx
        .recv()
        .map_err(|_| Error::Bluetooth("Windows audio watcher exited before starting".into()))?
}
