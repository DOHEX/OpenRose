//! Windows media controls around handoff:
//! - `pause_playback`: pauses every playing session through WinRT
//!   `GlobalSystemMediaTransportControlsSessionManager` (GSMTC).
//! - `route_output`: waits for the headphone's active render endpoint and sets
//!   it as default via `IPolicyConfig::SetDefaultEndpoint`, falling back to
//!   `Ok(false)` on failure so handoff never blocks.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use rose_session::Mac;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Media::Audio::{ERole, eCommunications, eConsole, eMultimedia};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows_core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

use super::audio;
use crate::{Error, Result};

const ROUTE_WAIT: Duration = Duration::from_secs(5);
const ROUTE_POLL: Duration = Duration::from_millis(150);

/// `CLSID_PolicyConfigClient` (`{870af99c-171d-4f9e-af0d-e63df40c2bc9}`),
/// stable across Windows Vista through Windows 11.
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Undocumented but stable Windows audio policy COM interface (`IPolicyConfig`).
/// Only `SetDefaultEndpoint` (vtable slot 13) is called; preceding slots preserve
/// the exact COM vtable layout.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn get_mix_format(&self, _id: PCWSTR, _fmt: *mut *mut c_void) -> HRESULT;
    unsafe fn get_device_format(
        &self,
        _id: PCWSTR,
        _default: i32,
        _fmt: *mut *mut c_void,
    ) -> HRESULT;
    unsafe fn reset_device_format(&self, _id: PCWSTR) -> HRESULT;
    unsafe fn set_device_format(
        &self,
        _id: PCWSTR,
        _endpoint_fmt: *mut c_void,
        _mix_fmt: *mut c_void,
    ) -> HRESULT;
    unsafe fn get_processing_period(
        &self,
        _id: PCWSTR,
        _default: i32,
        _default_period: *mut i64,
        _min_period: *mut i64,
    ) -> HRESULT;
    unsafe fn set_processing_period(&self, _id: PCWSTR, _period: *mut i64) -> HRESULT;
    unsafe fn get_share_mode(&self, _id: PCWSTR, _mode: *mut c_void) -> HRESULT;
    unsafe fn set_share_mode(&self, _id: PCWSTR, _mode: *mut c_void) -> HRESULT;
    unsafe fn get_property_value(
        &self,
        _id: PCWSTR,
        _key: *const c_void,
        _val: *mut c_void,
    ) -> HRESULT;
    unsafe fn set_property_value(
        &self,
        _id: PCWSTR,
        _key: *const c_void,
        _val: *mut c_void,
    ) -> HRESULT;
    unsafe fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> HRESULT;
    unsafe fn set_endpoint_visibility(&self, _id: PCWSTR, _visible: i32) -> HRESULT;
}

pub(super) async fn pause_playback() -> Result<usize> {
    tokio::task::spawn_blocking(|| {
        let _com = audio::ComGuard::init();
        let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| Error::Bluetooth(format!("GSMTC request: {e}")))?
            .join()
            .map_err(|e| Error::Bluetooth(format!("GSMTC manager: {e}")))?;
        let sessions =
            mgr.GetSessions().map_err(|e| Error::Bluetooth(format!("GSMTC sessions: {e}")))?;

        let mut paused = 0usize;
        let count = sessions.Size().unwrap_or(0);
        for i in 0..count {
            let Ok(session) = sessions.GetAt(i) else {
                continue;
            };
            let Ok(info) = session.GetPlaybackInfo() else {
                continue;
            };
            if info.PlaybackStatus().ok()
                != Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            {
                continue;
            }
            if let Ok(op) = session.TryPauseAsync()
                && op.join().unwrap_or(false)
            {
                paused += 1;
            }
        }
        Ok(paused)
    })
    .await
    .map_err(|e| Error::Bluetooth(format!("pause_playback task: {e}")))?
}

fn set_default_endpoint(endpoint_id: &str) -> bool {
    let _com = audio::ComGuard::init();
    // SAFETY: `CLSID_POLICY_CONFIG_CLIENT` implements `IPolicyConfig` in AudioSes.dll.
    let policy: IPolicyConfig =
        match unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) } {
            Ok(p) => p,
            Err(_) => return false,
        };
    let wide: Vec<u16> = endpoint_id.encode_utf16().chain(std::iter::once(0)).collect();
    let pcwstr = PCWSTR(wide.as_ptr());
    let mut ok = false;
    for role in [eConsole, eMultimedia, eCommunications] {
        // SAFETY: `wide` is null-terminated UTF-16 valid for the call duration.
        if unsafe { policy.set_default_endpoint(pcwstr, role) }.is_ok() {
            ok = true;
        }
    }
    ok
}

pub(super) async fn route_output(mac: Mac) -> Result<bool> {
    tokio::task::spawn_blocking(move || {
        let deadline = Instant::now() + ROUTE_WAIT;
        loop {
            if let Some(endpoint_id) = audio::find_active_render_endpoint_id(mac) {
                return Ok(set_default_endpoint(&endpoint_id));
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            std::thread::sleep(ROUTE_POLL);
        }
    })
    .await
    .map_err(|e| Error::Bluetooth(format!("route_output task: {e}")))?
}
