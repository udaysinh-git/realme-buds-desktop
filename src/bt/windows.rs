//! Windows: WinRT BluetoothDevice + RfcommDeviceService + StreamSocket.
//! Blocking `.join()` on a plain MTA thread; reconnects wait on ConnectionStatusChanged.

use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use windows::core::Interface;
use windows::Devices::Bluetooth::Rfcomm::RfcommDeviceService;
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket};
use windows::Storage::Streams::{DataReader, DataWriter, InputStreamOptions};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

use super::{Link, Transport};
use crate::proto;

pub fn init_thread() {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

pub struct WinRfcomm {
    device: Option<BluetoothDevice>,
    events: Option<Receiver<()>>,
    token: i64,
}

impl WinRfcomm {
    pub fn new() -> Self {
        WinRfcomm { device: None, events: None, token: 0 }
    }

    /// Paired classic devices whose name contains "realme" -> first match.
    fn find() -> windows::core::Result<Option<BluetoothDevice>> {
        let sel = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
        let all = DeviceInformation::FindAllAsyncAqsFilter(&sel)?.join()?;
        for info in all {
            if info.Name()?.to_string().to_lowercase().contains("realme") {
                if let Ok(dev) = BluetoothDevice::FromIdAsync(&info.Id()?)?.join() {
                    return Ok(Some(dev));
                }
            }
        }
        Ok(None)
    }

    fn device(&mut self) -> BluetoothDevice {
        if let Some(d) = &self.device {
            return d.clone();
        }
        // Bluetooth off or buds not paired yet: look again with a slow backoff
        let mut wait = 5u64;
        loop {
            if let Ok(Some(d)) = Self::find() {
                let (tx, rx) = mpsc::channel();
                let handler = TypedEventHandler::<BluetoothDevice, windows::core::IInspectable>::new(move |_, _| {
                    let _ = tx.send(());
                    Ok(())
                });
                self.token = d.ConnectionStatusChanged(&handler).unwrap_or_default();
                self.events = Some(rx);
                self.device = Some(d.clone());
                return d;
            }
            std::thread::sleep(Duration::from_secs(wait));
            wait = (wait * 2).min(60);
        }
    }

    fn open(dev: &BluetoothDevice) -> windows::core::Result<Link> {
        let uuid = windows::core::GUID::try_from(proto::VENDOR_UUID)?;
        let mut svc: Option<RfcommDeviceService> = None;
        for mode in [BluetoothCacheMode::Cached, BluetoothCacheMode::Uncached] {
            let res = dev.GetRfcommServicesWithCacheModeAsync(mode)?.join()?;
            for s in res.Services()? {
                if s.ServiceId()?.Uuid()? == uuid {
                    svc = Some(s);
                    break;
                }
            }
            if svc.is_some() {
                break;
            }
        }
        let svc = svc.ok_or_else(|| windows::core::Error::new(windows::core::HRESULT(0x80070490u32 as i32), "control channel not found"))?;
        let sock = StreamSocket::new()?;
        sock.ConnectWithProtectionLevelAsync(
            &svc.ConnectionHostName()?,
            &svc.ConnectionServiceName()?,
            SocketProtectionLevel::BluetoothEncryptionAllowNullAuthentication,
        )?
        .join()?;
        let reader = DataReader::CreateDataReader(&sock.InputStream()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        let writer = DataWriter::CreateDataWriter(&sock.OutputStream()?)?;
        Ok(Link {
            name: dev.Name()?.to_string(),
            reader: Box::new(SockReader { reader, _sock: sock.clone() }),
            writer: Box::new(SockWriter { writer, _sock: sock }),
        })
    }

    /// Block until the connection status changes, or `max` passes.
    fn wait(&self, max: Duration) {
        if let Some(rx) = &self.events {
            let _ = rx.recv_timeout(max);
            // collapse a burst of events into one wake
            while rx.try_recv().is_ok() {}
        } else {
            std::thread::sleep(max);
        }
    }
}

impl Drop for WinRfcomm {
    fn drop(&mut self) {
        if let Some(d) = &self.device {
            let _ = d.RemoveConnectionStatusChanged(self.token);
        }
    }
}

impl Transport for WinRfcomm {
    fn connect(&mut self) -> Link {
        let mut backoff = 4u64;
        loop {
            let dev = self.device();
            let connected = dev.ConnectionStatus().map(|s| s == BluetoothConnectionStatus::Connected).unwrap_or(false);
            if connected {
                match Self::open(&dev) {
                    Ok(link) => return link,
                    // connected for audio but the channel would not open: retry slowly
                    Err(_) => {
                        self.wait(Duration::from_secs(backoff));
                        backoff = (backoff * 2).min(120);
                    }
                }
            } else {
                backoff = 4;
                // nothing to do until Windows says the buds connected; wake hourly as a safety net
                self.wait(Duration::from_secs(3600));
            }
        }
    }
}

struct SockReader {
    reader: DataReader,
    _sock: StreamSocket,
}

impl Read for SockReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.reader.LoadAsync(buf.len() as u32).and_then(|op| op.join()).map_err(io)? as usize;
        if n == 0 {
            return Ok(0);
        }
        let n = n.min(buf.len());
        self.reader.ReadBytes(&mut buf[..n]).map_err(io)?;
        Ok(n)
    }
}

struct SockWriter {
    writer: DataWriter,
    _sock: StreamSocket,
}

impl Write for SockWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.writer.WriteBytes(buf).map_err(io)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.StoreAsync().and_then(|op| op.join()).map_err(io)?;
        Ok(())
    }
}

impl Drop for SockWriter {
    fn drop(&mut self) {
        // closing the socket ends the reader's pending load, which ends the session cleanly
        let _ = self._sock.cast::<windows::Foundation::IClosable>().and_then(|c| c.Close());
    }
}

fn io(e: windows::core::Error) -> std::io::Error {
    std::io::Error::other(e.message())
}
