//! The Bluetooth session: one thread that waits for the buds, opens the vendor channel through a
//! platform `Transport`, runs the refresh and the setters, and publishes State.

use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::proto::{self, State};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// What the window and the tray can ask for. Each maps to the matching BudsClient method.
#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    SetAnc(u8),
    SetMisc(u8, bool),
    SetTouch(u8, u16, u8),
    SetEq(u8),
    SetBand(u8, i8),
    SetVolBoost(bool),
    SetDynamicAudio(bool),
    Find(bool),
}

/// An open vendor channel: a byte stream in each direction.
pub struct Link {
    pub name: String,
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
}

/// A platform backend. `connect` blocks until the paired buds are connected to this computer and
/// the vendor RFCOMM channel is open. It is called again after every session ends, so it must wait
/// cheaply (connection events or a slow backoff, never a tight loop). A read returning 0 or an
/// error is the disconnected event.
pub trait Transport: Send {
    fn connect(&mut self) -> Link;
}

pub fn transport() -> Box<dyn Transport> {
    #[cfg(windows)]
    return Box::new(windows::WinRfcomm::new());
    #[cfg(target_os = "linux")]
    return Box::new(linux::BluezRfcomm::new());
    #[cfg(target_os = "macos")]
    return Box::new(macos::IoBluetoothRfcomm::new());
}

enum Msg {
    Cmd(Cmd),
    /// the reader saw the channel close
    Closed,
}

pub struct Handle {
    tx: Sender<Msg>,
}

impl Handle {
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(Msg::Cmd(c));
    }
}

/// Start the session thread. `publish` gets a copy of the State after every change.
pub fn start(publish: impl Fn(State) + Send + Sync + 'static) -> Handle {
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    // UNLINKED_NO_BT=1: run the window and tray without touching Bluetooth (for testing)
    if std::env::var_os("UNLINKED_NO_BT").is_some() {
        std::mem::forget(rx);
        return Handle { tx };
    }
    std::thread::Builder::new()
        .name("buds".into())
        .spawn(move || {
            #[cfg(windows)]
            windows::init_thread();
            let mut t = transport();
            run(&mut *t, rx, tx2, Arc::new(publish));
        })
        .expect("spawn bluetooth thread");
    Handle { tx }
}

fn run(t: &mut dyn Transport, rx: Receiver<Msg>, tx: Sender<Msg>, publish: Arc<dyn Fn(State) + Send + Sync>) {
    let state = Arc::new(Mutex::new(State::default()));
    loop {
        let link = t.connect();
        // commands from while we were away are stale
        while rx.try_recv().is_ok() {}
        let snapshot = {
            let mut s = state.lock().unwrap();
            s.name = link.name.clone();
            s.connected = true;
            s.clone()
        };
        publish(snapshot);

        let (reply_tx, reply_rx) = mpsc::channel::<u16>();
        let reader_state = state.clone();
        let reader_pub = publish.clone();
        let closed_tx = tx.clone();
        let mut reader = link.reader;
        std::thread::Builder::new()
            .name("buds-read".into())
            .spawn(move || {
                #[cfg(windows)]
                windows::init_thread();
                let mut deframer = proto::Deframer::default();
                let mut buf = [0u8; 1024];
                loop {
                    let n = match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    for (cmd, payload) in deframer.feed(&buf[..n]) {
                        if cmd & proto::RESP != 0 {
                            let _ = reply_tx.send(cmd & !proto::RESP);
                        }
                        let changed = {
                            let mut s = reader_state.lock().unwrap();
                            proto::apply(&mut s, cmd, &payload).then(|| s.clone())
                        };
                        if let Some(s) = changed {
                            reader_pub(s);
                        }
                    }
                }
                let _ = closed_tx.send(Msg::Closed);
            })
            .expect("spawn reader thread");

        let mut sess = Session { writer: link.writer, replies: reply_rx, seq: 0, state: state.clone(), alive: true };
        sess.refresh();
        while sess.alive {
            match rx.recv() {
                Ok(Msg::Cmd(c)) => sess.run(c),
                Ok(Msg::Closed) | Err(_) => break,
            }
        }
        drop(sess);
        // wait for the reader to notice if the writer failed first
        if let Ok(Msg::Closed) = rx.recv_timeout(Duration::from_secs(3)) {}
        let snapshot = {
            let mut s = state.lock().unwrap();
            s.connected = false;
            s.clone()
        };
        publish(snapshot);
    }
}

struct Session {
    writer: Box<dyn Write + Send>,
    replies: Receiver<u16>,
    seq: u8,
    state: Arc<Mutex<State>>,
    alive: bool,
}

impl Session {
    /// Send one command and wait up to 2 s for its reply (commands are serialized).
    fn send(&mut self, cmd: u16, payload: &[u8]) {
        if !self.alive {
            return;
        }
        while self.replies.try_recv().is_ok() {}
        let frame = proto::encode(cmd, self.seq, payload);
        self.seq = self.seq.wrapping_add(1);
        if self.writer.write_all(&frame).and_then(|_| self.writer.flush()).is_err() {
            self.alive = false;
            return;
        }
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left) {
                Ok(c) if c == cmd => return,
                Ok(_) => continue,
                Err(RecvTimeoutError::Timeout) => return,
                Err(RecvTimeoutError::Disconnected) => {
                    self.alive = false;
                    return;
                }
            }
        }
    }

    fn refresh(&mut self) {
        self.send(proto::BATTERY_REQ, &[]);
        self.send(proto::STATUS_REQ, &[]);
        for t in [proto::ANC_TYPE_MODE, proto::ANC_TYPE_CYCLE, proto::ANC_TYPE_LEVEL] {
            self.send(proto::ANC_REQ, &[t, 1]);
        }
        let mut misc = vec![proto::MISC_ALL.len() as u8];
        misc.extend_from_slice(&proto::MISC_ALL);
        self.send(proto::MISC_REQ, &misc);
        self.send(proto::EQ_CUSTOM_REQ, &[]);
        self.send(proto::EQ_PRESET_REQ, &[]);
        self.send(proto::VOLBOOST_REQ, &[]);
        self.send(proto::BANDS_REQ, &[]);
        self.send(proto::TOUCH_REQ, &[0x02, 0x03, 0x01]);
        self.send(proto::FIRMWARE_REQ, &[]);
        self.send(proto::MULTI_REQ, &[]);
        self.send(proto::SUB_SET, &[0x09, 0x01, 0x02, 0x03, 0x05, 0x06]);
    }

    fn set_misc(&mut self, kind: u8, on: bool) {
        self.send(proto::MISC_SET, &[kind, on as u8]);
        self.send(proto::MISC_REQ, &[1, kind]);
    }

    fn run(&mut self, c: Cmd) {
        match c {
            Cmd::Refresh => self.refresh(),
            Cmd::SetAnc(mode) => {
                self.send(proto::ANC_SET, &[proto::ANC_TYPE_MODE, 1, mode]);
                self.send(proto::ANC_REQ, &[proto::ANC_TYPE_MODE, 1]);
                self.send(proto::ANC_REQ, &[proto::ANC_TYPE_LEVEL, 1]);
            }
            Cmd::SetMisc(kind, on) => self.set_misc(kind, on),
            Cmd::SetTouch(side, gesture, action) => {
                let g = gesture.to_le_bytes();
                self.send(proto::TOUCH_SET, &[1, side, g[0], g[1], action]);
                self.send(proto::TOUCH_REQ, &[0x02, 0x03, 0x01]);
            }
            Cmd::SetEq(id) => {
                if proto::EQ_PRESETS.iter().any(|(k, _)| *k == id) {
                    self.send(proto::EQ_PRESET_SET, &[id]);
                } else {
                    let raw = self.state.lock().unwrap().custom_eqs.get(&id).map(|(_, raw)| raw.clone());
                    if let Some(raw) = raw {
                        self.send(proto::EQ_CUSTOM_SET, raw.get(1..).unwrap_or(&[]));
                    }
                }
                self.send(proto::EQ_PRESET_REQ, &[]);
            }
            Cmd::SetBand(band, value) => {
                self.send(proto::BAND_SET, &[0xFB, 0x05, value as u8, band]);
                self.send(proto::BANDS_REQ, &[]);
            }
            Cmd::SetVolBoost(on) => {
                self.send(proto::VOLBOOST_SET, &[on as u8]);
                self.send(proto::VOLBOOST_REQ, &[]);
            }
            Cmd::SetDynamicAudio(on) => {
                self.set_misc(proto::MISC_DYNAUDIO, on);
                self.send(proto::BANDS_REQ, &[]);
            }
            Cmd::Find(on) => self.send(proto::FIND_DEVICE, &[on as u8]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// Writer that records frames.
    struct Rec(Arc<Mutex<Vec<Vec<u8>>>>);
    impl Write for Rec {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().push(b.to_vec());
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn session() -> (Session, Arc<Mutex<Vec<Vec<u8>>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (_tx, rx) = channel();
        // no replies arrive, so every send times out after 2 s; keep tests short by closing it
        drop(_tx);
        let s = Session { writer: Box::new(Rec(log.clone())), replies: rx, seq: 0, state: Arc::new(Mutex::new(State::default())), alive: true };
        (s, log)
    }

    #[test]
    fn set_anc_payloads_match_client_py() {
        let (mut s, log) = session();
        s.alive = true;
        s.send(proto::ANC_SET, &[proto::ANC_TYPE_MODE, 1, 0x10]);
        assert_eq!(log.lock().unwrap()[0], proto::encode(0x0404, 0, &[1, 1, 0x10]));
    }
}
