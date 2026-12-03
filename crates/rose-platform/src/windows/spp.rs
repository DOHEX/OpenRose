//! Windows Classic RFCOMM / SPP control channel via WinRT
//! `RfcommDeviceService` and `StreamSocket`.
//!
//! Requires the headphone to be paired in Windows Bluetooth settings. Closing
//! the `StreamSocket` and `RfcommDeviceService` tears down only the RFCOMM
//! control link, leaving A2DP / HFP audio endpoints untouched.

use std::sync::Mutex;
use std::time::Duration;

use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::timeout;
use windows::Devices::Bluetooth::Rfcomm::{RfcommDeviceService, RfcommServiceId};
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothDevice};
use windows::Networking::Sockets::StreamSocket;
use windows::Storage::Streams::{DataReader, DataWriter, InputStreamOptions};

use super::parse_guid;
use crate::matching::mac_to_u64;
use crate::{Error, Result};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const READ_CHUNK: u32 = 1024;

pub(super) async fn connect(mac: Mac, uuid_str: &str) -> Result<(Link, SppHandle)> {
    let guid = parse_guid(uuid_str)?;
    let addr_u64 = mac_to_u64(mac);

    let device = timeout(
        CONNECT_TIMEOUT,
        BluetoothDevice::FromBluetoothAddressAsync(addr_u64)
            .map_err(|e| Error::Bluetooth(format!("BluetoothDevice::FromBluetoothAddressAsync: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("opening Classic Bluetooth device"))?
    .map_err(|e| Error::Bluetooth(format!("Classic device {mac}: {e}")))?;

    let paired = device
        .DeviceInformation()
        .and_then(|d| d.Pairing())
        .and_then(|p| p.IsPaired())
        .unwrap_or(false);
    if !paired {
        let _ = device.Close();
        return Err(Error::Bluetooth(format!(
            "{mac} is not paired in Windows Bluetooth settings; pair it before using SPP"
        )));
    }

    let service_id = RfcommServiceId::FromUuid(guid)
        .map_err(|e| Error::Transport(format!("RfcommServiceId {uuid_str}: {e}")))?;
    let res = timeout(
        CONNECT_TIMEOUT,
        device
            .GetRfcommServicesForIdWithCacheModeAsync(&service_id, BluetoothCacheMode::Uncached)
            .map_err(|e| Error::Bluetooth(format!("GetRfcommServicesForIdAsync: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("discovering RFCOMM SPP service"))?
    .map_err(|e| Error::Bluetooth(format!("RFCOMM discovery: {e}")))?;

    let service = {
        let services = res
            .Services()
            .map_err(|e| Error::Bluetooth(format!("RFCOMM services list: {e}")))?;
        if services.Size().unwrap_or(0) == 0 {
            let _ = device.Close();
            return Err(Error::Bluetooth(format!(
                "SPP service {uuid_str} not advertised by {mac}"
            )));
        }
        services
            .GetAt(0)
            .map_err(|e| Error::Bluetooth(format!("RFCOMM service GetAt(0): {e}")))?
    };

    let host = service
        .ConnectionHostName()
        .map_err(|e| Error::Bluetooth(format!("RFCOMM host name: {e}")))?;
    let svc_name = service
        .ConnectionServiceName()
        .map_err(|e| Error::Bluetooth(format!("RFCOMM service name: {e}")))?;
    let protection = service
        .ProtectionLevel()
        .map_err(|e| Error::Bluetooth(format!("RFCOMM protection level: {e}")))?;

    let socket = StreamSocket::new()
        .map_err(|e| Error::Bluetooth(format!("StreamSocket::new: {e}")))?;
    timeout(
        CONNECT_TIMEOUT,
        socket
            .ConnectWithProtectionLevelAsync(&host, &svc_name, protection)
            .map_err(|e| Error::Bluetooth(format!("StreamSocket connect: {e}")))?,
    )
    .await
    .map_err(|_| Error::Timeout("connecting RFCOMM SPP socket"))?
    .map_err(|e| Error::Bluetooth(format!("RFCOMM socket connect: {e}")))?;

    let input = socket
        .InputStream()
        .map_err(|e| Error::Bluetooth(format!("RFCOMM InputStream: {e}")))?;
    let output = socket
        .OutputStream()
        .map_err(|e| Error::Bluetooth(format!("RFCOMM OutputStream: {e}")))?;

    let reader = DataReader::CreateDataReader(&input)
        .map_err(|e| Error::Bluetooth(format!("DataReader: {e}")))?;
    let _ = reader.SetInputStreamOptions(InputStreamOptions::Partial);
    let writer = DataWriter::CreateDataWriter(&output)
        .map_err(|e| Error::Bluetooth(format!("DataWriter: {e}")))?;

    let (tx, rx) = mpsc::channel(64);
    let reader_task = tokio::spawn(async move {
        loop {
            let Ok(op) = reader.LoadAsync(READ_CHUNK) else {
                break;
            };
            let Ok(n) = op.await else {
                break;
            };
            if n == 0 {
                break;
            }
            let mut buf = vec![0u8; n as usize];
            if reader.ReadBytes(&mut buf).is_err() {
                break;
            }
            if tx.send(buf).await.is_err() {
                break;
            }
        }
    });

    let link = Link { notifications: rx, writer: Box::new(SppWriter { writer }) };
    let handle = SppHandle {
        inner: Mutex::new(Some(LiveSpp {
            socket,
            service,
            device,
            reader_abort: reader_task.abort_handle(),
        })),
    };
    Ok((link, handle))
}

struct SppWriter {
    writer: DataWriter,
}

impl FrameWriter for SppWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        let writer = self.writer.clone();
        let bytes = frame.to_vec();
        Box::pin(async move {
            writer
                .WriteBytes(&bytes)
                .map_err(|e| TransportError::Write(format!("SPP WriteBytes: {e}")))?;
            let store = writer
                .StoreAsync()
                .map_err(|e| TransportError::Write(format!("SPP StoreAsync: {e}")))?;
            timeout(WRITE_TIMEOUT, store)
                .await
                .map_err(|_| TransportError::Write("SPP write timed out".into()))?
                .map_err(|e| TransportError::Write(format!("SPP StoreAsync: {e}")))?;
            let flush = writer
                .FlushAsync()
                .map_err(|e| TransportError::Write(format!("SPP FlushAsync: {e}")))?;
            timeout(WRITE_TIMEOUT, flush)
                .await
                .map_err(|_| TransportError::Write("SPP flush timed out".into()))?
                .map_err(|e| TransportError::Write(format!("SPP FlushAsync: {e}")))?;
            Ok(())
        })
    }
}

struct LiveSpp {
    socket: StreamSocket,
    service: RfcommDeviceService,
    device: BluetoothDevice,
    reader_abort: AbortHandle,
}

pub(crate) struct SppHandle {
    inner: Mutex<Option<LiveSpp>>,
}

impl SppHandle {
    pub(super) async fn disconnect(&self) {
        let live = self.inner.lock().unwrap().take();
        if let Some(live) = live {
            live.reader_abort.abort();
            let _ = live.socket.Close();
            let _ = live.service.Close();
            let _ = live.device.Close();
        }
    }
}
