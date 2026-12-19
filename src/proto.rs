//! realme/OPPO earbud control protocol (vendor RFCOMM channel).
//!
//! Frame: AA, LEB128(len of rest), 00 00, cmd u16le, seq u8, payload_len u16le, payload.
//! Replies set bit 0x8000 on the command id. Unsolicited notifications use cmd 0x0204.

use std::collections::BTreeMap;

pub const VENDOR_UUID: &str = "0000079a-d102-11e1-9b23-00025b00a5a5";

pub const BATTERY_REQ: u16 = 0x0106;
pub const FIRMWARE_REQ: u16 = 0x0105;
pub const STATUS_REQ: u16 = 0x0109;
pub const TOUCH_REQ: u16 = 0x0108;
pub const TOUCH_SET: u16 = 0x0401;
pub const FIND_DEVICE: u16 = 0x0400;
pub const MISC_SET: u16 = 0x0403;
pub const MISC_REQ: u16 = 0x010D;
pub const ANC_SET: u16 = 0x0404;
pub const ANC_REQ: u16 = 0x010C;
pub const MULTI_REQ: u16 = 0x0112;
pub const SUB_SET: u16 = 0x0205;
pub const EQ_PRESET_REQ: u16 = 0x010F;
pub const EQ_PRESET_SET: u16 = 0x0406;
pub const EQ_CUSTOM_REQ: u16 = 0x0122;
pub const EQ_CUSTOM_SET: u16 = 0x0418;
pub const VOLBOOST_REQ: u16 = 0x0110;
pub const VOLBOOST_SET: u16 = 0x0407;
pub const FIT_TEST: u16 = 0x0405;
pub const BASS_REQ: u16 = 0x0124;
pub const BANDS_REQ: u16 = 0x012C;
pub const BAND_SET: u16 = 0x041B;
pub const NOTIFY: u16 = 0x0204;
pub const RESP: u16 = 0x8000;

pub const ANC_TYPE_MODE: u8 = 0x01;
pub const ANC_TYPE_CYCLE: u8 = 0x02;
pub const ANC_TYPE_LEVEL: u8 = 0x04;
pub const ANC_OFF: u8 = 0x01;
pub const ANC_TRANSPARENCY: u8 = 0x02;
pub const ANC_ON: u8 = 0x08;
/// Strength codes: 0x04 Low, 0x10 Normal, 0x08 High, 0x20 Adaptive.
pub const LEVELS: [u8; 4] = [0x04, 0x10, 0x08, 0x20];

pub const MISC_HIRES: u8 = 0x18;
pub const MISC_GAME: u8 = 0x06;
pub const MISC_MULTIPOINT: u8 = 0x11;
pub const MISC_AUTOPAUSE: u8 = 0x04;
pub const MISC_AUTOANSWER: u8 = 0x08;
pub const MISC_DYNAUDIO: u8 = 0x1D;
pub const MISC_ALL: [u8; 6] = [MISC_AUTOPAUSE, MISC_GAME, MISC_AUTOANSWER, MISC_MULTIPOINT, MISC_HIRES, MISC_DYNAUDIO];

pub const EQ_PRESETS: [(u8, &str); 4] = [(0x00, "Original sound"), (0x01, "Deep Bass"), (0x02, "Serenade"), (0x03, "Clear Bass")];
pub const BANDS: [(u8, &str); 3] = [(1, "Low"), (2, "Mid"), (3, "High")];

pub const SIDE_LEFT: u8 = 0x01;
pub const SIDE_RIGHT: u8 = 0x02;
pub const GESTURES: [(u16, &str); 3] = [(0x0201, "Double tap"), (0x0301, "Triple tap"), (0x0401, "Press and hold")];

pub fn action_name(code: u8, air6: bool) -> Option<&'static str> {
    Some(match code {
        0x00 => "None",
        0x01 => "Play / pause",
        0x05 => "Previous track",
        0x06 => "Next track",
        0x0B => "Volume up",
        0x0C => "Volume down",
        0x0D if air6 => "Switch device",
        0x04 => "Voice assistant",
        0x08 => "Noise control",
        0x11 => "Game mode",
        _ => return None,
    })
}

/// What realme Link offers per gesture on the Air7.
pub fn gesture_actions(gesture: u16, air6: bool) -> &'static [u8] {
    match gesture {
        0x0301 if air6 => &[0x01, 0x05, 0x06, 0x04, 0x0D, 0x00],
        0x0201 | 0x0301 => &[0x01, 0x05, 0x06, 0x04, 0x00],
        0x0401 => &[0x08, 0x04, 0x11, 0x00],
        _ => &[],
    }
}

pub fn leb128(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (n & 0x7F) as u8;
        n >>= 7;
        out.push(b | if n != 0 { 0x80 } else { 0 });
        if n == 0 {
            return out;
        }
    }
}

pub fn encode(cmd: u16, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = vec![0, 0];
    body.extend_from_slice(&cmd.to_le_bytes());
    body.push(seq);
    body.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    body.extend_from_slice(payload);
    let mut out = vec![0xAA];
    out.extend(leb128(body.len()));
    out.extend(body);
    out
}

#[derive(Default)]
pub struct Deframer {
    buf: Vec<u8>,
}

impl Deframer {
    pub fn feed(&mut self, data: &[u8]) -> Vec<(u16, Vec<u8>)> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(i) = self.buf.iter().position(|&b| b == 0xAA) else {
                self.buf.clear();
                break;
            };
            self.buf.drain(..i);
            let (mut n, mut shift, mut j) = (0usize, 0u32, 1usize);
            loop {
                if j >= self.buf.len() {
                    return out;
                }
                let b = self.buf[j];
                if shift < 63 {
                    n |= ((b & 0x7F) as usize) << shift;
                }
                shift += 7;
                j += 1;
                if b & 0x80 == 0 {
                    break;
                }
            }
            if self.buf.len() < j.saturating_add(n) {
                return out;
            }
            let pkt: Vec<u8> = self.buf.drain(..j + n).skip(j).collect();
            if pkt.len() >= 7 {
                let cmd = u16::from_le_bytes([pkt[2], pkt[3]]);
                let plen = u16::from_le_bytes([pkt[5], pkt[6]]) as usize;
                let end = (7 + plen).min(pkt.len());
                out.push((cmd, pkt[7..end].to_vec()));
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub mac: String,
    pub name: String,
    pub connected: bool,
    pub is_self: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PresetRead { Loading, Received, Failed }

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub connected: bool,
    pub name: String,
    pub firmware: String,
    /// 1 left, 2 right, 3 case -> (level, charging)
    pub battery: BTreeMap<u8, (Option<u8>, bool)>,
    /// 1 left, 2 right -> code
    pub wear: BTreeMap<u8, u8>,
    pub wear_reads: u64,
    pub anc_mode: Option<u8>,
    /// strength the user picked: 0x04/0x10/0x08/0x20
    pub anc_level: Option<u8>,
    /// depth smart ANC is applying now (type 4)
    pub anc_smart: Option<u8>,
    pub anc_cycle: Option<u8>,
    pub misc: BTreeMap<u8, bool>,
    pub touch: BTreeMap<(u8, u16), u8>,
    pub devices: Vec<Device>,
    pub eq_preset: Option<u8>,
    pub preset_read: PresetRead,
    /// id -> (name, raw entry bytes)
    pub custom_eqs: BTreeMap<u8, (String, Vec<u8>)>,
    pub bass: Option<i8>,
    pub fit: Option<[Option<u8>; 2]>,
    pub vol_boost: Option<bool>,
    pub bands: BTreeMap<u8, i8>,
}

impl State {
    pub fn can_locate(&self) -> bool {
        self.connected && self.is_air6() && matches!(
            (self.wear.get(&1).copied(), self.wear.get(&2).copied()),
            (Some(1), Some(0 | 1)) | (Some(0), Some(1))
        )
    }

    pub fn is_air6(&self) -> bool {
        // Keep Air6 Pro and other firmware families on the original path.
        let name: String = self.name.split_whitespace().collect();
        name.eq_ignore_ascii_case("realmebudsair6") || name.eq_ignore_ascii_case("budsair6")
    }
}

impl Default for State {
    fn default() -> Self {
        State {
            connected: false,
            name: "realme Buds".into(),
            firmware: String::new(),
            battery: BTreeMap::new(),
            wear: BTreeMap::new(),
            wear_reads: 0,
            anc_mode: None,
            anc_level: None,
            anc_smart: None,
            anc_cycle: None,
            misc: BTreeMap::new(),
            touch: BTreeMap::new(),
            devices: Vec::new(),
            eq_preset: None,
            preset_read: PresetRead::Loading,
            custom_eqs: BTreeMap::new(),
            bass: None,
            fit: None,
            vol_boost: None,
            bands: BTreeMap::new(),
        }
    }
}

/// Update state from one inbound packet. Returns true if anything changed.
/// Short or malformed payloads are read as far as they go instead of failing.
pub fn apply(state: &mut State, cmd: u16, p: &[u8]) -> bool {
    if matches!(cmd, 0x8124 | 0x0508) && state.is_air6() {
        let data = if cmd == 0x8124 && p.first() == Some(&0) { &p[1..] } else { p };
        if let [0xfb, 5, v] = data {
            if (-5..=5).contains(&(*v as i8)) {
                state.bass = Some(*v as i8);
                return true;
            }
        }
        return false;
    }
    if cmd == RESP | FIT_TEST && state.is_air6() {
        state.fit = if p.first() == Some(&0) { None } else { Some([None, None]) };
        return true;
    }
    if cmd == NOTIFY && !p.is_empty() {
        match p[0] {
            0x01 => battery(state, p),
            0x02 => wear(state, p),
            0x03 => anc(state, p),
            0x04 if p.len() >= 3 && state.is_air6() => {
                let mut result = [None; 2];
                for pair in p[1..].chunks_exact(2) {
                    if matches!(pair[0], 1 | 2) { result[pair[0] as usize - 1] = Some(pair[1]); }
                }
                state.fit = Some(result);
            }
            0x05 if p.len() >= 2 => {
                state.misc.insert(MISC_GAME, p[1] == 1);
            }
            0x06 => devices(state, p),
            _ => return false,
        }
        return true;
    }
    if cmd & RESP == 0 || p.is_empty() || p[0] != 0 {
        return false;
    }
    match cmd & !RESP {
        BATTERY_REQ => battery(state, p),
        FIRMWARE_REQ => state.firmware = firmware(p),
        STATUS_REQ if !state.is_air6() => wear(state, p),
        STATUS_REQ => {
            state.wear.remove(&1);
            state.wear.remove(&2);
            wear(state, p);
            state.wear_reads = state.wear_reads.wrapping_add(1);
        }
        ANC_REQ => anc(state, p),
        MISC_REQ => {
            let n = p.get(1).copied().unwrap_or(0) as usize;
            for i in 0..n {
                let (Some(&t), Some(&v)) = (p.get(2 + 2 * i), p.get(3 + 2 * i)) else { break };
                state.misc.insert(t, v == 1);
            }
        }
        TOUCH_REQ => {
            let mut i = 2;
            while i + 3 < p.len() {
                let gesture = u16::from_le_bytes([p[i + 1], p[i + 2]]);
                state.touch.insert((p[i], gesture), p[i + 3]);
                i += 4;
            }
        }
        MULTI_REQ => devices(state, p),
        EQ_PRESET_REQ if p.len() > 1 => state.eq_preset = Some(p[1]),
        VOLBOOST_REQ if p.len() > 1 => state.vol_boost = Some(p[1] == 1),
        BANDS_REQ if p.len() > 1 => {
            for i in 0..p[1] as usize {
                if let Some(e) = p.get(2 + 4 * i..6 + 4 * i) {
                    state.bands.insert(e[3], e[2] as i8);
                }
            }
        }
        EQ_CUSTOM_REQ if p.len() > 1 => custom_eqs(state, p),
        _ => return false,
    }
    true
}

/// 0x8122: 00, count, entries of [flag, min, max, id, nameLen, name, n, (u16 freq, s8 gain)*n].
fn custom_eqs(state: &mut State, p: &[u8]) {
    let mut out = BTreeMap::new();
    let mut i = 2;
    for _ in 0..p[1] {
        if i + 6 > p.len() {
            break;
        }
        let nlen = p[i + 4] as usize;
        let Some(&nb) = p.get(i + 5 + nlen) else { break };
        let name = String::from_utf8_lossy(&p[i + 5..i + 5 + nlen]).into_owned();
        let end = i + 6 + nlen + 3 * nb as usize;
        if end > p.len() && state.is_air6() { return; }
        let end = end.min(p.len());
        out.insert(p[i + 3], (name, p[i..end].to_vec()));
        i = end;
    }
    if state.is_air6() {
        // Never replace a complete list with a truncated reply.
        if out.len() != p[1] as usize { return; }
        state.preset_read = PresetRead::Received;
    }
    state.custom_eqs = out;
}

/// A custom entry starts with the selected flag on read and action 2 on write.
/// Preserve its UTF-8 name, firmware-specific frequencies and signed limits.
pub fn eq_bands(raw: &[u8]) -> Option<Vec<(u16, i8)>> {
    let count = 5 + *raw.get(4)? as usize;
    let n = *raw.get(count)? as usize;
    let data = &raw[count + 1..];
    if n == 0 || data.len() != 3 * n { return None; }
    Some(data.chunks_exact(3).map(|b| (u16::from_le_bytes([b[0], b[1]]), b[2] as i8)).collect())
}

pub fn custom_write(raw: &[u8], gains: Option<&[i8]>) -> Option<Vec<u8>> {
    let bands = eq_bands(raw)?;
    let mut payload = raw.to_vec();
    payload[0] = 2;
    if let Some(gains) = gains {
        let limits = (raw[1] as i8)..=(raw[2] as i8);
        if gains.len() != bands.len() || !gains.iter().all(|g| limits.contains(g)) { return None; }
        for (i, &gain) in gains.iter().enumerate() {
            payload[8 + raw[4] as usize + i * 3] = gain as u8;
        }
    }
    Some(payload)
}

fn battery(state: &mut State, p: &[u8]) {
    let mut i = 2;
    while i + 1 < p.len() {
        let (idx, raw) = (p[i], p[i + 1]);
        i += 2;
        if idx == 0xFF {
            continue;
        }
        let lvl = raw & 0x7F;
        let lvl = if idx == 3 && lvl == 0 { None } else { Some(lvl) };
        state.battery.insert(idx, (lvl, raw & 0x80 != 0));
    }
}

fn wear(state: &mut State, p: &[u8]) {
    let n = p.get(1).copied().unwrap_or(0) as usize;
    for i in 0..n {
        let (Some(&side), Some(&v)) = (p.get(2 + 2 * i), p.get(3 + 2 * i)) else { break };
        state.wear.insert(side, v);
    }
}

fn anc(state: &mut State, p: &[u8]) {
    // [type, 01, value]; notifications may carry a trailing 00
    let rest = &p[1..];
    let (t, v) = match rest.len() {
        0 | 1 => return,
        2 => (rest[0], rest[1]),
        _ => (rest[0], rest[2]),
    };
    match t {
        ANC_TYPE_MODE => {
            if LEVELS.contains(&v) {
                state.anc_mode = Some(ANC_ON);
                state.anc_level = Some(v);
            } else {
                state.anc_mode = Some(v);
            }
        }
        ANC_TYPE_CYCLE => state.anc_cycle = Some(v),
        // not the chosen strength: the buds answer 0x10 here whatever mode is set
        ANC_TYPE_LEVEL => state.anc_smart = Some(v),
        _ => {}
    }
}

fn firmware(p: &[u8]) -> String {
    let raw = p.get(2..).unwrap_or(&[]);
    let end = raw.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    let s = String::from_utf8_lossy(&raw[..end]).trim().to_string();
    let parts: Vec<&str> = s.split(',').collect();
    let mut i = 0;
    while i + 2 < parts.len() {
        if parts[i + 1] == "2" {
            return parts[i + 2].to_string();
        }
        i += 3;
    }
    s
}

fn devices(state: &mut State, p: &[u8]) {
    let mut out = Vec::new();
    let mut i = 2;
    let n = if p.len() > 1 { p[1] } else { 0 };
    for _ in 0..n {
        if i + 10 > p.len() {
            break;
        }
        let mac = p[i..i + 6].iter().rev().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
        let nlen = p[i + 9] as usize;
        let raw = &p[(i + 10).min(p.len())..(i + 10 + nlen).min(p.len())];
        let end = raw.iter().rposition(|&b| b != 0).map_or(0, |k| k + 1);
        out.push(Device {
            mac,
            name: String::from_utf8_lossy(&raw[..end]).into_owned(),
            connected: p[i + 7] == 2,
            is_self: p[i + 8] == 1,
        });
        i += 10 + nlen;
    }
    state.devices = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air6_readback() {
        let mut s = State::default();
        for name in ["realme Buds Air6 Pro", "realme Buds Air7", "realme Buds Air60"] {
            s.name = name.into();
            assert!(!s.is_air6());
        }
        for name in ["realme Buds Air6", "REALME Buds Air 6", "Buds Air6"] {
            s.name = name.into();
            assert!(s.is_air6());
        }
        // Air6 firmware 1.1.0.71
        assert!(apply(&mut s, 0x8106, &hex("00 03 01 5a 02 5a 03 00")));
        assert_eq!(s.battery[&1], (Some(90), false));
        assert_eq!(s.battery[&3], (None, false));
        assert!(apply(&mut s, 0x810c, &hex("00 01 01 20")));
        assert_eq!(s.anc_level, Some(0x20));
        assert!(!apply(&mut s, 0x810c, &hex("01 01 01 00")));
        assert!(apply(&mut s, 0x810f, &[0, 5]));
        assert_eq!(s.eq_preset, Some(5));
    }

    #[test]
    fn air6_preset_read_distinguishes_pending_empty_and_incomplete() {
        let mut s = State { name: "realme Buds Air6".into(), ..Default::default() };
        let cmd = RESP | EQ_CUSTOM_REQ;
        apply(&mut s, cmd, &[0, 1]);
        assert_eq!(s.preset_read, PresetRead::Loading);
        s.preset_read = PresetRead::Failed;
        apply(&mut s, cmd, &hex("00 01 01 fa 06 05 02 41 42 01 3e 00 fe"));
        assert_eq!(s.preset_read, PresetRead::Received);
        apply(&mut s, cmd, &[0, 2, 1]);
        assert!(s.custom_eqs.contains_key(&5));
        apply(&mut s, cmd, &[0, 0]);
        assert!(s.custom_eqs.is_empty());
        assert_eq!(s.preset_read, PresetRead::Received);
    }

    #[test]
    fn custom_eq_payload() {
        let raw = hex("01 fa 06 05 02 41 42 02 3e 00 fe 80 3e 04");
        assert_eq!(eq_bands(&raw).unwrap(), [(62, -2), (16000, 4)]);
        assert_eq!(custom_write(&raw, None).unwrap(), hex("02 fa 06 05 02 41 42 02 3e 00 fe 80 3e 04"));
        assert_eq!(custom_write(&raw, Some(&[-6, 6])).unwrap(), hex("02 fa 06 05 02 41 42 02 3e 00 fa 80 3e 06"));
        assert!(custom_write(&raw, Some(&[-7, 1])).is_none());
        assert!(custom_write(&raw[..13], None).is_none());
    }

    #[test]
    fn air6_bass_and_fit() {
        let mut s = State { name: "realme Buds Air7".into(), ..Default::default() };
        apply(&mut s, 0x8124, &[0, 251, 5, 255]);
        apply(&mut s, NOTIFY, &[4, 1, 1, 2, 1]);
        assert_eq!((s.bass, s.fit), (None, None));
        s.name = "realme Buds Air6".into();
        assert!(apply(&mut s, 0x8124, &[0, 251, 5, 255]));
        assert_eq!(s.bass, Some(-1));
        assert!(!apply(&mut s, 0x8124, &[0, 251, 5, 6]));
        assert!(apply(&mut s, NOTIFY, &[4, 1, 1, 2, 1]));
        assert_eq!(s.fit, Some([Some(1), Some(1)]));
        assert!(apply(&mut s, NOTIFY, &[4, 2, 6]));
        assert_eq!(s.fit, Some([None, Some(6)]));
    }

    #[test]
    fn locator_requires_fresh_out_of_ear_status() {
        let mut s = State { connected: true, name: "realme Buds Air6".into(), ..Default::default() };
        assert!(!s.can_locate());
        for (left, right, expected) in [(1,1,true), (1,0,true), (3,1,false), (1,3,false), (0,0,false)] {
            apply(&mut s, RESP | STATUS_REQ, &[0,2,1,left,2,right]);
            assert_eq!(s.can_locate(), expected);
        }
        apply(&mut s, RESP | STATUS_REQ, &[0,1,1,1]);
        assert!(!s.can_locate());
    }

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|h| u8::from_str_radix(h, 16).unwrap()).collect()
    }

    // Byte sequences captured from real Air7 buds and the realme Link app.
    const VECTORS: &[(u16, &str, bool)] = &[
        (0x8106, "00 03 01 64 02 64 03 00", true),
        (0x0204, "01 03 01 e4 02 12 03 b4", true),
        (0x0204, "02 03 01 01 02 01 03 04", true),
        (0x8109, "00 02 01 03 02 00", true),
        (0x810c, "00 01 01 08", true),
        (0x810c, "00 01 01 10", true),
        (0x810c, "00 04 01 10", true),
        (0x810c, "00 02 01 0a", true),
        (0x0204, "03 02 01 0b 00", true),
        (0x0204, "03 01 01 02 00", true),
        (0x0204, "03 04 20", true),
        (0x810d, "00 06 04 01 06 00 08 00 11 01 18 01 1d 00", true),
        (0x0204, "05 01", true),
        (0x8108, "00 0a 02 01 01 00 02 01 02 01 02 01 03 06 02 01 04 08 02 01 06 00 01 01 01 00 01 01 02 00 01 01 03 06 01 01 04 08 01 01 06 00", true),
        (0x8105, "00 09 31 2c 31 2c 31 31 31 2c 31 2c 32 2c 31 2e 31 2e 30 2e 36 36 2c 31 2c 33 2c 31 2e 31 2e 30 2e 36 36 00", true),
        (0x810f, "00 02", true),
        (0x8110, "00 01", true),
        (0x812c, "00 03 fb 05 00 01 fb 05 02 02 fb 05 fd 03", true),
        (0x8122, "00 02 01 00 05 04 03 41 62 63 02 3c 00 03 fa 01 00 01 00 05 05 02 58 59 01 10 27 02", true),
        (0x8112, "00 02 11 22 33 44 55 66 00 02 01 04 50 43 20 41 aa bb cc dd ee ff 00 01 00 05 50 68 6f 6e 65", true),
        (0x0204, "06 01 11 22 33 44 55 66 00 01 01 04 50 43 20 41", true),
        (0x8106, "01 03 01 64", false),
        (0x0106, "00 03 01 64", false),
    ];

    #[test]
    fn apply_captured_frames() {
        let mut s = State::default();
        for (cmd, h, changed) in VECTORS {
            assert_eq!(apply(&mut s, *cmd, &hex(h)), *changed, "{cmd:04x} {h}");
        }
        assert_eq!(s.firmware, "1.1.0.66");
        let bat: Vec<_> = s.battery.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(bat, vec![(1, (Some(100), true)), (2, (Some(18), false)), (3, (Some(52), true))]);
        let wear: Vec<_> = s.wear.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(wear, vec![(1, 3), (2, 0), (3, 4)]);
        assert_eq!(s.anc_mode, Some(ANC_TRANSPARENCY));
        assert_eq!(s.anc_level, Some(0x10));
        assert_eq!(s.anc_smart, Some(0x20));
        assert_eq!(s.anc_cycle, Some(0x0b));
        let misc: Vec<_> = s.misc.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(misc, vec![(4, true), (6, true), (8, false), (17, true), (24, true), (29, false)]);
        let touch: Vec<_> = s.touch.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(
            touch,
            vec![
                ((1, 257), 0), ((1, 513), 0), ((1, 769), 6), ((1, 1025), 8), ((1, 1537), 0),
                ((2, 257), 0), ((2, 513), 1), ((2, 769), 6), ((2, 1025), 8), ((2, 1537), 0),
            ]
        );
        assert_eq!(s.devices, vec![Device { mac: "66:55:44:33:22:11".into(), name: "PC A".into(), connected: false, is_self: true }]);
        assert_eq!(s.eq_preset, Some(2));
        assert_eq!(s.custom_eqs.len(), 2);
        assert_eq!(s.custom_eqs[&4], ("Abc".into(), hex("01 00 05 04 03 41 62 63 02 3c 00 03 fa 01 00")));
        assert_eq!(s.custom_eqs[&5], ("XY".into(), hex("01 00 05 05 02 58 59 01 10 27 02")));
        assert_eq!(s.vol_boost, Some(true));
        let bands: Vec<_> = s.bands.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(bands, vec![(1, 0), (2, 2), (3, -3)]);
    }

    #[test]
    fn smart_read_never_overwrites_strength() {
        let mut s = State::default();
        apply(&mut s, 0x810c, &hex("00 01 01 08"));
        apply(&mut s, 0x810c, &hex("00 04 01 10"));
        assert_eq!((s.anc_mode, s.anc_level, s.anc_smart), (Some(ANC_ON), Some(0x08), Some(0x10)));
        apply(&mut s, 0x0204, &hex("03 01 01 01 00"));
        assert_eq!((s.anc_mode, s.anc_level), (Some(ANC_OFF), Some(0x08)));
    }

    #[test]
    fn devices_two_entries() {
        let mut s = State::default();
        apply(&mut s, 0x8112, &hex("00 02 11 22 33 44 55 66 00 02 01 04 50 43 20 41 aa bb cc dd ee ff 00 01 00 05 50 68 6f 6e 65"));
        assert_eq!(s.devices.len(), 2);
        assert!(s.devices[0].connected && s.devices[0].is_self);
        assert_eq!((s.devices[1].name.as_str(), s.devices[1].connected, s.devices[1].mac.as_str()), ("Phone", false, "FF:EE:DD:CC:BB:AA"));
    }

    #[test]
    fn short_payloads_do_not_panic() {
        let mut s = State::default();
        for cmd in [0x8106u16, 0x8109, 0x810c, 0x810d, 0x8108, 0x8105, 0x810f, 0x8110, 0x812c, 0x8122, 0x8112, 0x0204] {
            for p in [&[0u8][..], &[0, 5], &[0, 5, 1], &[0, 3, 1, 2, 3], &[1], &[3, 1], &[6, 9, 1, 2, 3]] {
                apply(&mut s, cmd, p);
            }
        }
    }

    #[test]
    fn encode_known_frames() {
        assert_eq!(encode(0x0404, 5, &[1, 1, 8]), hex("aa 0a 00 00 04 04 05 03 00 01 01 08"));
        assert_eq!(encode(0x0106, 255, &[]), hex("aa 07 00 00 06 01 ff 00 00"));
        assert_eq!(leb128(300), hex("ac 02"));
    }

    #[test]
    fn deframer_splits_and_resyncs() {
        let mut d = Deframer::default();
        let f = encode(0x8106, 3, &hex("00 03 01 64 02 64 03 00"));
        let mut first = vec![1, 2];
        first.extend_from_slice(&f[..5]);
        assert!(d.feed(&first).is_empty());
        let mut second = f[5..].to_vec();
        second.extend_from_slice(&f[..3]);
        let a = d.feed(&second);
        assert_eq!(a, vec![(0x8106, hex("00 03 01 64 02 64 03 00"))]);
        let b = d.feed(&f[3..]);
        assert_eq!(b, a);
    }
}
