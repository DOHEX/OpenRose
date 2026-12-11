//! Paired Bluetooth devices from WinRT device enumeration: btleplug has no
//! pairing-state query (deviceplug/btleplug#459) and never sees Classic
//! devices, so scans list these as `Source::Cache` from here.

use rose_session::Mac;
use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows_core::HSTRING;

use crate::matching::mac_from_u64;

/// Device ids and names matching an AQS selector.
async fn find_all(aqs: windows_core::Result<HSTRING>) -> Vec<(HSTRING, Option<String>)> {
    let Ok(aqs) = aqs else { return Vec::new() };
    let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&aqs) else { return Vec::new() };
    let Ok(infos) = op.await else { return Vec::new() };
    (0..infos.Size().unwrap_or(0))
        .filter_map(|i| {
            let info = infos.GetAt(i).ok()?;
            let id = info.Id().ok()?;
            Some((id, non_empty(info.Name())))
        })
        .collect()
}

fn non_empty(name: windows_core::Result<HSTRING>) -> Option<String> {
    name.ok().map(|s| s.to_string_lossy()).filter(|s| !s.is_empty())
}

/// Every paired device's address and name: LE devices first, then Classic
/// ones (which catches SPP-capable models not yet cached as LE). A device
/// can appear in both.
pub(super) async fn devices() -> Vec<(Mac, Option<String>)> {
    let mut out = Vec::new();
    for (id, fallback_name) in
        find_all(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)).await
    {
        let Ok(dev_op) = BluetoothLEDevice::FromIdAsync(&id) else { continue };
        let Ok(dev) = dev_op.await else { continue };
        if let Ok(addr) = dev.BluetoothAddress() {
            out.push((mac_from_u64(addr), non_empty(dev.Name()).or(fallback_name)));
        }
        let _ = dev.Close();
    }
    for (id, fallback_name) in
        find_all(BluetoothDevice::GetDeviceSelectorFromPairingState(true)).await
    {
        let Ok(dev_op) = BluetoothDevice::FromIdAsync(&id) else { continue };
        let Ok(dev) = dev_op.await else { continue };
        if let Ok(addr) = dev.BluetoothAddress() {
            out.push((mac_from_u64(addr), non_empty(dev.Name()).or(fallback_name)));
        }
        let _ = dev.Close();
    }
    out
}
