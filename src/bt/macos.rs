//! macOS: IOBluetooth RFCOMM through the objc2 crates. Finds the paired Air7, runs an SDP query
//! for the vendor UUID, opens the RFCOMM channel on a dedicated thread that runs its own run loop
//! for the delegate callbacks. Untested: built only in CI.

use std::ffi::c_void;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSObjectProtocol, NSRunLoop};
use objc2_io_bluetooth::{IOBluetoothDevice, IOBluetoothRFCOMMChannel, IOBluetoothRFCOMMChannelDelegate, IOBluetoothSDPUUID};

use super::{Link, Transport};
use crate::proto;

struct Ivars {
    tx: Sender<Option<Vec<u8>>>,
    closed: Arc<AtomicBool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "UnlinkedRfcommDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl IOBluetoothRFCOMMChannelDelegate for Delegate {
        #[unsafe(method(rfcommChannelData:data:length:))]
        unsafe fn channel_data(&self, _c: Option<&IOBluetoothRFCOMMChannel>, data: *mut c_void, len: usize) {
            let bytes = unsafe { std::slice::from_raw_parts(data as *const u8, len) }.to_vec();
            let _ = self.ivars().tx.send(Some(bytes));
        }

        #[unsafe(method(rfcommChannelClosed:))]
        unsafe fn channel_closed(&self, _c: Option<&IOBluetoothRFCOMMChannel>) {
            self.ivars().closed.store(true, Ordering::SeqCst);
            let _ = self.ivars().tx.send(None);
        }
    }
);

impl Delegate {
    fn new(tx: Sender<Option<Vec<u8>>>, closed: Arc<AtomicBool>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { tx, closed });
        unsafe { msg_send![super(this), init] }
    }
}

/// The channel object crosses to the writer thread. IOBluetooth documents writeSync as usable from
/// any thread with a run loop; this is the part most in need of testing on a Mac.
struct Chan(Retained<IOBluetoothRFCOMMChannel>);
unsafe impl Send for Chan {}

fn uuid_bytes() -> [u8; 16] {
    let hex: String = proto::VENDOR_UUID.chars().filter(|c| *c != '-').collect();
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0);
    }
    out
}

/// A paired device whose name contains "realme".
fn find() -> Option<Retained<IOBluetoothDevice>> {
    let devices = unsafe { IOBluetoothDevice::pairedDevices() }?;
    for i in 0..devices.count() {
        let obj = devices.objectAtIndex(i);
        if let Ok(dev) = obj.downcast::<IOBluetoothDevice>() {
            let name = unsafe { dev.name() }.to_string();
            if name.to_lowercase().contains("realme") {
                return Some(dev);
            }
        }
    }
    None
}

pub struct IoBluetoothRfcomm;

impl IoBluetoothRfcomm {
    pub fn new() -> Self {
        IoBluetoothRfcomm
    }
}

/// Open the channel on its own thread and keep that thread's run loop going until it closes.
fn open() -> Option<Link> {
    let (ready_tx, ready_rx) = mpsc::channel::<Option<(String, Chan, Receiver<Option<Vec<u8>>>, Arc<AtomicBool>)>>();
    std::thread::spawn(move || {
        let Some(dev) = find() else {
            let _ = ready_tx.send(None);
            return;
        };
        if !unsafe { dev.isConnected() } {
            let _ = ready_tx.send(None);
            return;
        }
        let name = unsafe { dev.name() }.to_string();
        let bytes = uuid_bytes();
        let uuid = unsafe { IOBluetoothSDPUUID::uuidWithBytes_length(bytes.as_ptr() as *const c_void, 16) };
        let mut record = unsafe { dev.getServiceRecordForUUID(uuid.as_deref()) };
        if record.is_none() {
            unsafe { dev.performSDPQuery(None) };
            // the query completes asynchronously; give it a moment on this run loop
            run_for(Duration::from_secs(5));
            record = unsafe { dev.getServiceRecordForUUID(uuid.as_deref()) };
        }
        let Some(record) = record else {
            let _ = ready_tx.send(None);
            return;
        };
        let mut id: u8 = 0;
        if unsafe { record.getRFCOMMChannelID(&mut id) } != 0 {
            let _ = ready_tx.send(None);
            return;
        }
        let (tx, rx) = mpsc::channel();
        let closed = Arc::new(AtomicBool::new(false));
        let delegate = Delegate::new(tx, closed.clone());
        let proto_obj = ProtocolObject::<dyn IOBluetoothRFCOMMChannelDelegate>::from_ref(&*delegate);
        let mut chan: Option<Retained<IOBluetoothRFCOMMChannel>> = None;
        let status = unsafe { dev.openRFCOMMChannelSync_withChannelID_delegate(Some(&mut chan), id, Some(proto_obj.as_ref())) };
        let Some(chan) = chan.filter(|_| status == 0) else {
            let _ = ready_tx.send(None);
            return;
        };
        let _ = ready_tx.send(Some((name, Chan(chan.clone()), rx, closed.clone())));
        while !closed.load(Ordering::SeqCst) {
            run_for(Duration::from_secs(3600));
        }
        drop(delegate);
    });
    let (name, chan, rx, closed) = ready_rx.recv().ok()??;
    Some(Link { name, reader: Box::new(ChanReader { rx, pending: Vec::new() }), writer: Box::new(ChanWriter { chan, closed }) })
}

fn run_for(d: Duration) {
    unsafe {
        let date = NSDate::dateWithTimeIntervalSinceNow(d.as_secs_f64());
        NSRunLoop::currentRunLoop().runMode_beforeDate(NSDefaultRunLoopMode, &date);
    }
}

impl Transport for IoBluetoothRfcomm {
    fn connect(&mut self) -> Link {
        // IOBluetooth has connection notifications, but they need the main run loop; a slow
        // backoff on a plain thread is cheap enough here
        let mut wait = 5u64;
        loop {
            if let Some(link) = open() {
                return link;
            }
            std::thread::sleep(Duration::from_secs(wait));
            wait = (wait * 2).min(60);
        }
    }
}

struct ChanReader {
    rx: Receiver<Option<Vec<u8>>>,
    pending: Vec<u8>,
}

impl Read for ChanReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pending.is_empty() {
            match self.rx.recv() {
                Ok(Some(b)) => self.pending = b,
                Ok(None) | Err(_) => return Ok(0),
            }
        }
        let n = self.pending.len().min(buf.len());
        buf[..n].copy_from_slice(&self.pending[..n]);
        self.pending.drain(..n);
        Ok(n)
    }
}

struct ChanWriter {
    chan: Chan,
    closed: Arc<AtomicBool>,
}

impl Write for ChanWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("channel closed"));
        }
        let mut data = buf.to_vec();
        let r = unsafe { self.chan.0.writeSync_length(data.as_mut_ptr() as *mut c_void, data.len() as u16) };
        if r != 0 {
            return Err(std::io::Error::other(format!("writeSync failed: {r}")));
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for ChanWriter {
    fn drop(&mut self) {
        unsafe {
            let _ = self.chan.0.closeChannel();
        }
    }
}
