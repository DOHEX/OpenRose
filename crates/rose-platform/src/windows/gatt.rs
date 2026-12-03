//! Windows WinRT BLE GATT backend: advertisement scanning, paired-device
//! cache enumeration (`Source::Cache`), GATT service/characteristic binding,
//! and notification streaming.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rose_proto::Transport;
use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattCharacteristicProperties,
    GattClientCharacteristicConfigurationDescriptorValue, GattCommunicationStatus,
    GattDeviceService, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};
use windows_core::{GUID, Ref};

use super::parse_guid;
use crate::matching::{advert_hex, identify_device, mac_from_u64, mac_to_u64};
use crate::{Advert, DeviceId, Error, Result, Source};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Seen {
    name: Option<String>,
    rssi: Option<i16>,
    manufacturer: Vec<(u16, Vec<u8>)>,
    source: Option<Source>,
}

fn read_buffer(buf: &IBuffer) -> Option<Vec<u8>> {
    let len = buf.Length().ok()? as usize;
    if len == 0 {
        return Some(Vec::new());
    }
    let reader = DataReader::FromBuffer(buf).ok()?;
    let mut bytes = vec![0u8; len];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

fn format_guid(g: GUID) -> String {
    format!("{g:?}").to_ascii_lowercase()
}

// ---------------------------------------------------------------- scan

async fn collect_paired(seen: &mut HashMap<Mac, Seen>) {
    // Paired BLE devices.
    let le_items = if let Ok(aqs) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)
        && let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&aqs)
        && let Ok(infos) = op.await
    {
        (0..infos.Size().unwrap_or(0))
            .filter_map(|i| {
                let info = infos.GetAt(i).ok()?;
                let id = info.Id().ok()?;
                let fallback_name =
                    info.Name().ok().map(|s| s.to_string()).filter(|s| !s.is_empty());
                Some((id, fallback_name))
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    for (id, fallback_name) in le_items {
        let Ok(dev_op) = BluetoothLEDevice::FromIdAsync(&id) else { continue };
        let Ok(dev) = dev_op.await else { continue };
        if let Ok(addr) = dev.BluetoothAddress() {
            let mac = mac_from_u64(addr);
            let name = dev
                .Name()
                .ok()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .or(fallback_name);
            let entry = seen.entry(mac).or_default();
            if entry.name.is_none() {
                entry.name = name;
            }
            entry.source.get_or_insert(Source::Cache);
        }
        let _ = dev.Close();
    }

    // Paired Classic devices (catches SPP-capable models not yet cached as LE).
    let classic_items = if let Ok(aqs) = BluetoothDevice::GetDeviceSelectorFromPairingState(true)
        && let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&aqs)
        && let Ok(infos) = op.await
    {
        (0..infos.Size().unwrap_or(0))
            .filter_map(|i| {
                let info = infos.GetAt(i).ok()?;
                let id = info.Id().ok()?;
                let fallback_name =
                    info.Name().ok().map(|s| s.to_string()).filter(|s| !s.is_empty());
                Some((id, fallback_name))
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    for (id, fallback_name) in classic_items {
        let Ok(dev_op) = BluetoothDevice::FromIdAsync(&id) else { continue };
        let Ok(dev) = dev_op.await else { continue };
        if let Ok(addr) = dev.BluetoothAddress() {
            let mac = mac_from_u64(addr);
            let name = dev
                .Name()
                .ok()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .or(fallback_name);
            let entry = seen.entry(mac).or_default();
            if entry.name.is_none() {
                entry.name = name;
            }
            entry.source.get_or_insert(Source::Cache);
        }
        let _ = dev.Close();
    }
}

pub(super) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let watcher = BluetoothLEAdvertisementWatcher::new()
        .map_err(|e| Error::Bluetooth(format!("BLE watcher: {e}")))?;
    let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);

    let seen: Arc<Mutex<HashMap<Mac, Seen>>> = Arc::new(Mutex::new(HashMap::new()));
    let token = {
        let seen_cb = seen.clone();
        let handler = TypedEventHandler::new(
            move |_sender: Ref<BluetoothLEAdvertisementWatcher>,
                  args: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let Some(args) = args.as_ref() else {
                    return Ok(());
                };
                let Ok(addr) = args.BluetoothAddress() else {
                    return Ok(());
                };
                let mac = mac_from_u64(addr);
                let rssi = args.RawSignalStrengthInDBm().ok();
                let mut local_name = None;
                let mut mfgs = Vec::new();
                if let Ok(adv) = args.Advertisement() {
                    if let Ok(name) = adv.LocalName() {
                        let s = name.to_string();
                        if !s.is_empty() {
                            local_name = Some(s);
                        }
                    }
                    if let Ok(list) = adv.ManufacturerData() {
                        for i in 0..list.Size().unwrap_or(0) {
                            if let Ok(item) = list.GetAt(i)
                                && let (Ok(cid), Ok(buf)) = (item.CompanyId(), item.Data())
                                && let Some(bytes) = read_buffer(&buf)
                            {
                                mfgs.push((cid, bytes));
                            }
                        }
                    }
                }

                let mut map = seen_cb.lock().unwrap();
                let entry = map.entry(mac).or_default();
                if local_name.is_some() {
                    entry.name = local_name;
                }
                if rssi.is_some() {
                    entry.rssi = rssi;
                }
                if !mfgs.is_empty() {
                    entry.manufacturer = mfgs;
                }
                entry.source = Some(Source::Advertisement);
                Ok(())
            },
        );
        watcher
            .Received(&handler)
            .map_err(|e| Error::Bluetooth(format!("BLE watcher Received: {e}")))?
    };
    watcher
        .Start()
        .map_err(|e| Error::Bluetooth(format!("BLE watcher Start: {e}")))?;

    sleep(duration).await;

    let _ = watcher.Stop();
    let _ = watcher.RemoveReceived(token);

    let mut map = std::mem::take(&mut *seen.lock().unwrap());
    collect_paired(&mut map).await;

    let mut adverts: Vec<Advert> = map
        .into_iter()
        .map(|(mac, entry)| {
            let mfg_refs: Vec<(u16, &[u8])> =
                entry.manufacturer.iter().map(|(c, b)| (*c, b.as_slice())).collect();
            let manufacturer_hex = advert_hex(&mfg_refs);
            let model = identify_device(entry.name.as_deref(), &mfg_refs);
            Advert {
                device: DeviceId::from_address(mac.to_string()),
                name: entry.name,
                rssi: entry.rssi,
                manufacturer_hex,
                model,
                source: entry.source.unwrap_or(Source::Advertisement),
            }
        })
        .collect();

    adverts.sort_by(|a, b| {
        b.model
            .is_some()
            .cmp(&a.model.is_some())
            .then_with(|| b.rssi.unwrap_or(i16::MIN).cmp(&a.rssi.unwrap_or(i16::MIN)))
    });
    Ok(adverts)
}

// ---------------------------------------------------------------- connect

pub(super) async fn connect(mac: Mac, transport: &Transport) -> Result<(Link, GattHandle)> {
    let service_guid = parse_guid(transport.service)?;
    let write_guid = parse_guid(transport.write)?;
    let notify_guid = parse_guid(transport.notify)?;

    let addr_u64 = mac_to_u64(mac);
    let device = timeout(
        CONNECT_TIMEOUT,
        BluetoothLEDevice::FromBluetoothAddressAsync(addr_u64)
            .map_err(|e| Error::Bluetooth(format!("FromBluetoothAddressAsync: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("opening BLE device"))?
    .map_err(|e| Error::Bluetooth(format!("BLE device {mac}: {e}")))?;

    let services_res = timeout(
        CONNECT_TIMEOUT,
        device
            .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .map_err(|e| Error::Bluetooth(format!("GetGattServicesAsync: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("discovering GATT services"))?
    .map_err(|e| Error::Bluetooth(format!("GetGattServicesAsync: {e}")))?;

    let service = {
        let status = services_res
            .Status()
            .map_err(|e| Error::Bluetooth(format!("GATT services status: {e}")))?;
        if status != GattCommunicationStatus::Success {
            let _ = device.Close();
            return Err(Error::Bluetooth(format!(
                "GATT service discovery failed ({status:?})"
            )));
        }
        let services = services_res
            .Services()
            .map_err(|e| Error::Bluetooth(format!("GATT services list: {e}")))?;
        let mut found_uuids = Vec::new();
        let mut matched_service: Option<GattDeviceService> = None;
        for i in 0..services.Size().unwrap_or(0) {
            let Ok(svc) = services.GetAt(i) else { continue };
            let Ok(u) = svc.Uuid() else { continue };
            if u == service_guid {
                matched_service = Some(svc);
                break;
            }
            found_uuids.push(format_guid(u));
            let _ = svc.Close();
        }
        match matched_service {
            Some(s) => s,
            None => {
                let _ = device.Close();
                return Err(Error::ServiceNotFound {
                    service: transport.service,
                    found: found_uuids,
                });
            }
        }
    };
    let chars_res = timeout(
        CONNECT_TIMEOUT,
        service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .map_err(|e| Error::Bluetooth(format!("GetCharacteristicsAsync: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("discovering GATT characteristics"))?
    .map_err(|e| Error::Bluetooth(format!("GetCharacteristicsAsync: {e}")))?;
    let (write_char, notify_char) = {
        if chars_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            let _ = service.Close();
            let _ = device.Close();
            return Err(Error::Bluetooth("GATT characteristic discovery failed".into()));
        }
        let chars = chars_res
            .Characteristics()
            .map_err(|e| Error::Bluetooth(format!("GATT characteristics list: {e}")))?;
        let mut write_char: Option<GattCharacteristic> = None;
        let mut notify_char: Option<GattCharacteristic> = None;
        for i in 0..chars.Size().unwrap_or(0) {
            let Ok(ch) = chars.GetAt(i) else { continue };
            let Ok(u) = ch.Uuid() else { continue };
            if u == write_guid {
                write_char = Some(ch.clone());
            }
            if u == notify_guid {
                notify_char = Some(ch);
            }
        }
        match (write_char, notify_char) {
            (Some(w), Some(n)) => (w, n),
            _ => {
                let _ = service.Close();
                let _ = device.Close();
                return Err(Error::Bluetooth(
                    "control service is missing write or notify characteristic".into(),
                ));
            }
        }
    };

    let props = write_char
        .CharacteristicProperties()
        .unwrap_or(GattCharacteristicProperties::None);
    let write_option = if props.contains(GattCharacteristicProperties::Write) {
        GattWriteOption::WriteWithResponse
    } else {
        GattWriteOption::WriteWithoutResponse
    };

    let (rx_tx, rx) = mpsc::channel(64);
    let shared_tx = Arc::new(Mutex::new(Some(rx_tx)));

    let value_token = {
        let notify_tx = shared_tx.clone();
        let value_handler = TypedEventHandler::new(
            move |_sender: Ref<GattCharacteristic>, args: Ref<GattValueChangedEventArgs>| {
                if let Some(args) = args.as_ref()
                    && let Ok(buf) = args.CharacteristicValue()
                    && let Some(bytes) = read_buffer(&buf)
                    && let Some(tx) = notify_tx.lock().unwrap().as_ref()
                {
                    let _ = tx.try_send(bytes);
                }
                Ok(())
            },
        );
        notify_char
            .ValueChanged(&value_handler)
            .map_err(|e| Error::Bluetooth(format!("GATT ValueChanged: {e}")))?
    };

    let status_token = {
        let status_tx = shared_tx.clone();
        let status_handler = TypedEventHandler::new(
            move |sender: Ref<BluetoothLEDevice>, _args: Ref<windows_core::IInspectable>| {
                if let Some(dev) = sender.as_ref()
                    && dev.ConnectionStatus().ok() == Some(BluetoothConnectionStatus::Disconnected)
                {
                    status_tx.lock().unwrap().take();
                }
                Ok(())
            },
        );
        device
            .ConnectionStatusChanged(&status_handler)
            .map_err(|e| Error::Bluetooth(format!("ConnectionStatusChanged: {e}")))?
    };
    let cccd_status = timeout(
        CONNECT_TIMEOUT,
        notify_char
            .WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::Notify,
            )
            .map_err(|e| Error::Bluetooth(format!("enable GATT notify: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("subscribing to GATT notifications"))?
    .map_err(|e| Error::Bluetooth(format!("enable GATT notify: {e}")))?;

    if cccd_status != GattCommunicationStatus::Success {
        let _ = notify_char.RemoveValueChanged(value_token);
        let _ = device.RemoveConnectionStatusChanged(status_token);
        let _ = service.Close();
        let _ = device.Close();
        return Err(Error::Bluetooth(format!(
            "failed to subscribe to GATT notifications ({cccd_status:?})"
        )));
    }

    let link = Link { notifications: rx, writer: Box::new(GattWriter { write_char, write_option }) };
    let handle = GattHandle {
        inner: Mutex::new(Some(LiveGatt {
            device,
            service,
            notify_char,
            value_token,
            status_token,
            rx_tx: shared_tx,
        })),
    };
    Ok((link, handle))
}

// ---------------------------------------------------------------- writer / handle

struct GattWriter {
    write_char: GattCharacteristic,
    write_option: GattWriteOption,
}

impl FrameWriter for GattWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        let ch = self.write_char.clone();
        let opt = self.write_option;
        let bytes = frame.to_vec();
        Box::pin(async move {
            let op = {
                let writer = DataWriter::new()
                    .map_err(|e| TransportError::Write(format!("DataWriter: {e}")))?;
                writer
                    .WriteBytes(&bytes)
                    .map_err(|e| TransportError::Write(format!("WriteBytes: {e}")))?;
                let buffer = writer
                    .DetachBuffer()
                    .map_err(|e| TransportError::Write(format!("DetachBuffer: {e}")))?;
                ch.WriteValueWithOptionAsync(&buffer, opt)
                    .map_err(|e| TransportError::Write(format!("WriteValueWithOptionAsync: {e}")))?
            };
            let status = timeout(WRITE_TIMEOUT, op)
                .await
                .map_err(|_| TransportError::Write("GATT write timed out".into()))?
                .map_err(|e| TransportError::Write(format!("GATT write: {e}")))?;
            match status {
                GattCommunicationStatus::Success => Ok(()),
                GattCommunicationStatus::Unreachable => Err(TransportError::Disconnected),
                other => Err(TransportError::Write(format!("GATT write failed ({other:?})"))),
            }
        })
    }
}

struct LiveGatt {
    device: BluetoothLEDevice,
    service: GattDeviceService,
    notify_char: GattCharacteristic,
    value_token: i64,
    status_token: i64,
    rx_tx: Arc<Mutex<Option<mpsc::Sender<Vec<u8>>>>>,
}

pub(crate) struct GattHandle {
    inner: Mutex<Option<LiveGatt>>,
}

impl GattHandle {
    pub(super) async fn disconnect(&self) {
        let live = self.inner.lock().unwrap().take();
        let Some(live) = live else {
            return;
        };
        live.rx_tx.lock().unwrap().take();
        if let Ok(op) = live
            .notify_char
            .WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::None,
            )
        {
            let _ = timeout(Duration::from_secs(2), op).await;
        }
        let _ = live.notify_char.RemoveValueChanged(live.value_token);
        let _ = live.device.RemoveConnectionStatusChanged(live.status_token);
        let _ = live.service.Close();
        let _ = live.device.Close();
    }
}
