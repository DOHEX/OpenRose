//! macOS CoreAudio HAL integration: Bluetooth audio device presence, default
//! output routing, and audio-device change notifications.
//!
//! `pause_playback` conservatively returns `Ok(0)`: macOS has no public API to
//! pause arbitrary system media (private `MediaRemote.framework` is restricted
//! on macOS 15.4+, and synthetic media keys can launch Apple Music when idle).

use std::collections::HashSet;
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2_core_audio::{
    AudioDeviceID, AudioObjectAddPropertyListenerBlock, AudioObjectGetPropertyData,
    AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectSetPropertyData, kAudioDevicePropertyDeviceUID, kAudioDevicePropertyStreams,
    kAudioDevicePropertyTransportType, kAudioDeviceTransportTypeBluetooth,
    kAudioDeviceTransportTypeBluetoothLE, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioHardwarePropertyDevices, kAudioHardwarePropertyRunLoop, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_core_foundation::{CFRetained, CFRunLoop, CFString};
use rose_session::Mac;
use tokio::sync::broadcast;

use crate::matching::extract_mac_from_id;
use crate::{AudioChange, Error, Result};

const ROUTE_WAIT: Duration = Duration::from_secs(5);
const ROUTE_POLL: Duration = Duration::from_millis(150);

#[derive(Debug, Clone)]
struct BluetoothAudioDevice {
    id: AudioDeviceID,
    mac: Mac,
    has_output: bool,
}

fn system_object() -> AudioObjectID {
    kAudioObjectSystemObject as AudioObjectID
}

static DETACH_RUNLOOP: Once = Once::new();

/// Detaches CoreAudio's HAL notification run loop from the calling thread so
/// `coreaudiod` keeps the in-process device cache fresh and delivers property
/// listener callbacks even when the main thread runs Tokio instead of `CFRunLoopRun`.
fn ensure_hal_runloop() {
    DETACH_RUNLOOP.call_once(|| {
        let addr = AudioObjectPropertyAddress {
            mSelector: kAudioHardwarePropertyRunLoop,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain,
        };
        let mut null_rl: *const CFRunLoop = ptr::null();
        // SAFETY: setting `kAudioHardwarePropertyRunLoop` to NULL tells CoreAudio
        // to manage its own internal notification run loop thread.
        let _ = unsafe {
            AudioObjectSetPropertyData(
                system_object(),
                NonNull::from(&addr),
                0,
                ptr::null(),
                size_of::<*const CFRunLoop>() as u32,
                NonNull::from(&mut null_rl).cast::<c_void>(),
            )
        };
    });
}

fn list_audio_device_ids() -> Vec<AudioDeviceID> {
    ensure_hal_runloop();
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDevices,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: `addr` and `size` are valid stack pointers for CoreAudio's property query.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            system_object(),
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let count = (size as usize) / size_of::<AudioDeviceID>();
    let mut ids = vec![0u32; count];
    // SAFETY: `ids` has capacity `count * size_of::<AudioDeviceID>() == size`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system_object(),
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::new(ids.as_mut_ptr().cast::<c_void>()).expect("non-null vec ptr"),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    let actual = (size as usize) / size_of::<AudioDeviceID>();
    ids.truncate(actual);
    ids
}

fn device_transport_type(id: AudioDeviceID) -> Option<u32> {
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyTransportType,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut transport: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: reading a `u32` property into a stack `u32`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            id,
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut transport).cast::<c_void>(),
        )
    };
    (status == 0).then_some(transport)
}

fn device_uid(id: AudioDeviceID) -> Option<String> {
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyDeviceUID,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut raw: *const CFString = ptr::null();
    let mut size = size_of::<*const CFString>() as u32;
    // SAFETY: CoreAudio writes a +1 retained `CFStringRef` into `raw` on success.
    let status = unsafe {
        AudioObjectGetPropertyData(
            id,
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut raw).cast::<c_void>(),
        )
    };
    if status != 0 {
        return None;
    }
    let ptr = NonNull::new(raw.cast_mut())?;
    // SAFETY: CoreAudio transferred ownership (+1 retain) of this `CFString` to us.
    let cf = unsafe { CFRetained::from_raw(ptr) };
    Some(cf.to_string())
}

fn device_has_output_streams(id: AudioDeviceID) -> bool {
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyStreams,
        mScope: kAudioObjectPropertyScopeOutput,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: querying byte size of the output stream array.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            id,
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    status == 0 && size > 0
}

fn list_bluetooth_audio_devices() -> Vec<BluetoothAudioDevice> {
    list_audio_device_ids()
        .into_iter()
        .filter_map(|id| {
            let transport = device_transport_type(id)?;
            if transport != kAudioDeviceTransportTypeBluetooth
                && transport != kAudioDeviceTransportTypeBluetoothLE
            {
                return None;
            }
            let uid = device_uid(id)?;
            let mac = extract_mac_from_id(&uid)?;
            let has_output = device_has_output_streams(id);
            Some(BluetoothAudioDevice { id, mac, has_output })
        })
        .collect()
}

pub(super) fn has_bluetooth_audio_device(mac: Mac) -> bool {
    list_bluetooth_audio_devices().iter().any(|d| d.mac == mac)
}

fn set_default_output_device(id: AudioDeviceID) -> Result<()> {
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDefaultOutputDevice,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut dev_id = id;
    // SAFETY: setting `kAudioHardwarePropertyDefaultOutputDevice` with a valid `AudioDeviceID`.
    let status = unsafe {
        AudioObjectSetPropertyData(
            system_object(),
            NonNull::from(&addr),
            0,
            ptr::null(),
            size_of::<AudioDeviceID>() as u32,
            NonNull::from(&mut dev_id).cast::<c_void>(),
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(Error::Bluetooth(format!("CoreAudio set default output failed (OSStatus {status})")))
    }
}

pub(super) async fn route_output(mac: Mac) -> Result<bool> {
    tokio::task::spawn_blocking(move || {
        let deadline = Instant::now() + ROUTE_WAIT;
        loop {
            if let Some(dev) =
                list_bluetooth_audio_devices().into_iter().find(|d| d.mac == mac && d.has_output)
            {
                set_default_output_device(dev.id)?;
                return Ok(true);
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

pub(super) async fn pause_playback() -> Result<usize> {
    Ok(0)
}

/// Registers a process-wide CoreAudio property listener on `kAudioHardwarePropertyDevices`
/// so Bluetooth audio profile attach/detach emits `AudioChange` immediately.
pub(super) fn watch_audio_devices(tx: broadcast::Sender<AudioChange>) {
    ensure_hal_runloop();
    let initial: HashSet<Mac> = list_bluetooth_audio_devices().into_iter().map(|d| d.mac).collect();
    let known = Mutex::new(initial);
    let queue = DispatchQueue::new("io.github.dohex.openrose.audio", DispatchQueueAttr::SERIAL);
    let block =
        RcBlock::new(move |_num_addrs: u32, _addrs: NonNull<AudioObjectPropertyAddress>| {
            let current: HashSet<Mac> =
                list_bluetooth_audio_devices().into_iter().map(|d| d.mac).collect();
            let mut prev = known.lock().unwrap();
            for mac in current.symmetric_difference(&prev) {
                let _ = tx.send(AudioChange { mac: *mac });
            }
            *prev = current;
        });

    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDevices,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let raw_block = RcBlock::as_ptr(&block);
    // SAFETY: `raw_block` and `queue` are leaked for the process lifetime because
    // the broadcast watcher runs once per process.
    let status = unsafe {
        AudioObjectAddPropertyListenerBlock(
            system_object(),
            NonNull::from(&addr),
            Some(&queue),
            raw_block,
        )
    };
    if status == 0 {
        std::mem::forget(block);
        std::mem::forget(queue);
    }
}
