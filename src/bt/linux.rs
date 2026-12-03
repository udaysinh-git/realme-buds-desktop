//! Linux: BlueZ over D-Bus with zbus (pure Rust). Registers a client profile for the vendor UUID
//! with ProfileManager1, calls Device1.ConnectProfile and takes the RFCOMM socket fd that BlueZ
//! hands over in Profile1.NewConnection. Untested: built only in CI.

use std::collections::HashMap;
use std::fs::File;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{Link, Transport};
use crate::proto;

const PROFILE_PATH: &str = "/org/unlinked/profile";

struct Profile {
    tx: Mutex<Sender<std::os::fd::OwnedFd>>,
}

#[zbus::interface(name = "org.bluez.Profile1")]
impl Profile {
    fn release(&self) {}

    fn new_connection(&self, _device: OwnedObjectPath, fd: zbus::zvariant::OwnedFd, _props: HashMap<String, OwnedValue>) {
        let _ = self.tx.lock().unwrap().send(fd.into());
    }

    fn request_disconnection(&self, _device: OwnedObjectPath) {}
}

pub struct BluezRfcomm {
    conn: Option<Connection>,
    fds: Option<Receiver<std::os::fd::OwnedFd>>,
    changes: Option<Receiver<()>>,
    device: Option<(OwnedObjectPath, String)>,
}

type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

impl BluezRfcomm {
    pub fn new() -> Self {
        BluezRfcomm { conn: None, fds: None, changes: None, device: None }
    }

    /// Connect to the system bus and register the profile once.
    fn setup(&mut self) -> zbus::Result<Connection> {
        if let Some(c) = &self.conn {
            return Ok(c.clone());
        }
        let conn = Connection::system()?;
        let (tx, rx) = mpsc::channel();
        conn.object_server().at(PROFILE_PATH, Profile { tx: Mutex::new(tx) })?;
        let mut opts: HashMap<&str, Value> = HashMap::new();
        opts.insert("Name", Value::from("Unlinked"));
        opts.insert("Role", Value::from("client"));
        opts.insert("AutoConnect", Value::from(false));
        let pm = Proxy::new(&conn, "org.bluez", "/org/bluez", "org.bluez.ProfileManager1")?;
        let path = ObjectPath::try_from(PROFILE_PATH)?;
        let _: () = pm.call("RegisterProfile", &(path, proto::VENDOR_UUID, opts))?;
        self.fds = Some(rx);
        self.conn = Some(conn.clone());
        Ok(conn)
    }

    /// A paired device whose name contains "realme".
    fn find(conn: &Connection) -> zbus::Result<Option<(OwnedObjectPath, String)>> {
        let om = Proxy::new(conn, "org.bluez", "/", "org.freedesktop.DBus.ObjectManager")?;
        let objects: Managed = om.call("GetManagedObjects", &())?;
        for (path, ifaces) in objects {
            let Some(dev) = ifaces.get("org.bluez.Device1") else { continue };
            let paired = dev.get("Paired").and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
            let name = dev
                .get("Alias")
                .or_else(|| dev.get("Name"))
                .and_then(|v| <&str>::try_from(v).ok().map(str::to_string))
                .unwrap_or_default();
            if paired && name.to_lowercase().contains("realme") {
                return Ok(Some((path, name)));
            }
        }
        Ok(None)
    }

    fn device(&mut self) -> (Connection, OwnedObjectPath, String) {
        let mut wait = 5u64;
        loop {
            if let Ok(conn) = self.setup() {
                if let Some((p, n)) = &self.device {
                    return (conn, p.clone(), n.clone());
                }
                if let Ok(Some((p, n))) = Self::find(&conn) {
                    self.watch(&conn, &p);
                    self.device = Some((p.clone(), n.clone()));
                    return (conn, p, n);
                }
            }
            std::thread::sleep(Duration::from_secs(wait));
            wait = (wait * 2).min(60);
        }
    }

    /// Wake the connect loop whenever the device's Connected property changes.
    fn watch(&mut self, conn: &Connection, path: &OwnedObjectPath) {
        let (tx, rx) = mpsc::channel();
        let conn = conn.clone();
        let path = path.clone();
        std::thread::spawn(move || {
            let Ok(p) = Proxy::new(&conn, "org.bluez", path.as_str(), "org.bluez.Device1") else { return };
            for _ in p.receive_property_changed::<bool>("Connected") {
                if tx.send(()).is_err() {
                    break;
                }
            }
        });
        self.changes = Some(rx);
    }

    fn wait(&self, max: Duration) {
        match &self.changes {
            Some(rx) => {
                let _ = rx.recv_timeout(max);
                while rx.try_recv().is_ok() {}
            }
            None => std::thread::sleep(max),
        }
    }

    fn open(&self, conn: &Connection, path: &OwnedObjectPath) -> Option<File> {
        let dev = Proxy::new(conn, "org.bluez", path.as_str(), "org.bluez.Device1").ok()?;
        if !dev.get_property::<bool>("Connected").unwrap_or(false) {
            return None;
        }
        let fds = self.fds.as_ref()?;
        while fds.try_recv().is_ok() {}
        let _: zbus::Result<()> = dev.call("ConnectProfile", &(proto::VENDOR_UUID,));
        fds.recv_timeout(Duration::from_secs(20)).ok().map(File::from)
    }
}

impl Transport for BluezRfcomm {
    fn connect(&mut self) -> Link {
        let mut backoff = 4u64;
        loop {
            let (conn, path, name) = self.device();
            let connected = Proxy::new(&conn, "org.bluez", path.as_str(), "org.bluez.Device1")
                .and_then(|d| d.get_property::<bool>("Connected"))
                .unwrap_or(false);
            if !connected {
                backoff = 4;
                self.wait(Duration::from_secs(3600));
                continue;
            }
            if let Some(f) = self.open(&conn, &path) {
                if let Ok(w) = f.try_clone() {
                    return Link { name, reader: Box::new(f), writer: Box::new(w) };
                }
            }
            self.wait(Duration::from_secs(backoff));
            backoff = (backoff * 2).min(120);
        }
    }
}
