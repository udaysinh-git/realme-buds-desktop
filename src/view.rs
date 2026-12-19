//! State to window properties: which photo, readings, stops and toggles the window shows.

use std::rc::Rc;

use slint::{ModelRc, SharedString, VecModel};

use crate::photos::{Photos, COLOURS};
use crate::proto::{self, State};
use crate::{DeviceData, MainWindow, MenuEntry, Photo, Reading, TileData, TouchData};

/// Noise control, left to right: how much of the outside gets in. Every stop is one set_anc(code).
pub const NOISE_STOPS: [(u8, &str); 6] = [
    (proto::ANC_TRANSPARENCY, "Transparency"),
    (proto::ANC_OFF, "Off"),
    (0x04, "Light"),
    (0x10, "Medium"),
    (0x08, "Deep"),
    (0x20, "Smart"),
];

pub fn wave_amp(code: Option<u8>) -> (f32, f32) {
    match code {
        Some(proto::ANC_TRANSPARENCY) => (1.0, 1.0),
        Some(proto::ANC_OFF) => (0.6, 0.6),
        Some(0x04) => (0.35, 0.35),
        Some(0x10) => (0.2, 0.2),
        Some(0x08) => (0.08, 0.08),
        Some(0x20) => (0.9, 0.1),
        _ => (0.6, 0.6),
    }
}

pub const IN_CASE: u8 = 0x00;
pub const OUT_OF_EAR: u8 = 0x01;
pub const IN_EAR: u8 = 0x03;

fn wear_text(code: Option<u8>) -> Option<&'static str> {
    match code? {
        IN_CASE => Some("in case"),
        OUT_OF_EAR => Some("out of ear"),
        IN_EAR => Some("in ear"),
        _ => None,
    }
}

pub struct TileDef {
    pub caption: &'static str,
    pub tip: &'static str,
    /// misc switch id, or None for the volume enhancer
    pub misc: Option<u8>,
}

pub const TILES: [TileDef; 6] = [
    TileDef { caption: "Game mode", tip: "Lowers latency so sound stays in sync with the picture.", misc: Some(proto::MISC_GAME) },
    TileDef { caption: "HD sound", tip: "Uses LHDC 5.0 on phones that support it; Windows uses AAC or SBC.", misc: Some(proto::MISC_HIRES) },
    TileDef { caption: "Volume enhancer", tip: "Raises the maximum volume of the buds.", misc: None },
    TileDef { caption: "Dual connection", tip: "Stays connected to two devices at once and switches between them.", misc: Some(proto::MISC_MULTIPOINT) },
    TileDef { caption: "Auto play/pause", tip: "Taking a bud out pauses playback; putting it back in resumes.", misc: Some(proto::MISC_AUTOPAUSE) },
    TileDef { caption: "Auto-answer", tip: "Taking a bud out of the case and wearing it answers an incoming call.", misc: Some(proto::MISC_AUTOANSWER) },
];

/// The rail stop for a state, or None when the mode is unknown.
pub fn noise_key(s: &State) -> Option<u8> {
    match s.anc_mode? {
        proto::ANC_ON => Some(match s.anc_level {
            Some(l) if proto::LEVELS.contains(&l) => l,
            _ => 0x10,
        }),
        m @ (proto::ANC_OFF | proto::ANC_TRANSPARENCY) => Some(m),
        _ => None,
    }
}

pub fn noise_index(code: Option<u8>) -> i32 {
    code.and_then(|c| NOISE_STOPS.iter().position(|(k, _)| *k == c)).map_or(-1, |i| i as i32)
}

/// EQ options in display order: (id, name).
pub fn eq_items(s: &State) -> Vec<(u8, String)> {
    let mut v: Vec<(u8, String)> =
        proto::EQ_PRESETS.iter().map(|(k, n)| (*k, if *k == 0 { "Original".to_string() } else { n.to_string() })).collect();
    // This firmware still accepts the two slot IDs when the list read times out.
    // Never invent band data or override an explicit empty list.
    if s.is_air6() && s.firmware == "1.1.0.71" && s.custom_eqs.is_empty()
        && s.preset_read == proto::PresetRead::Failed
    {
        v.extend([(4, "Custom1".into()), (5, "Custom2".into())]);
    }
    v.extend(s.custom_eqs.iter().map(|(k, (n, _))| (*k, n.clone())));
    v
}

/// The wave: a still line of summed sines whose amplitude is how much outside sound gets in.
pub fn wave_path(a0: f32, a1: f32) -> String {
    use std::f32::consts::PI;
    use std::fmt::Write;
    let (w, h) = (408.0f32, 56.0f32);
    let (mid, room) = (h / 2.0, h / 2.0 - 5.0);
    let n = (w / 2.0) as usize;
    let mut out = String::with_capacity(n * 16);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let x = t * w;
        let s = 0.55 * (2.0 * PI * (4.2 * t) + 0.6).sin()
            + 0.30 * (2.0 * PI * (9.7 * t) + 1.9).sin()
            + 0.15 * (2.0 * PI * (17.3 * t) + 0.3).sin();
        let k = ((t - 0.38) / 0.24).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let env = a0 + (a1 - a0) * k;
        let edge = (t / 0.06).min((1.0 - t) / 0.06).min(1.0);
        let y = mid - s * env * edge * room;
        let _ = write!(out, "{}{:.2} {:.2} ", if i == 0 { "M" } else { "L" }, x, y);
    }
    out
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}

fn photo(p: &mut Photos, colour: u8, kind: &'static str, cx: f32, cy: f32, h: f32, opacity: f32, scale: f32) -> Photo {
    let s = p.get(colour, kind, h, opacity, scale);
    Photo { img: s.img, x: cx - s.w / 2.0, y: cy - s.h / 2.0, w: s.w, h: s.h }
}

/// The hero: product photos in the buds' real places, each battery reading under its object.
fn case_view(s: &State, photos: &mut Photos, colour: u8, scale: f32) -> (Vec<Photo>, Vec<Reading>) {
    const PH: f32 = 162.0;
    const D: f32 = 126.0;
    let cx = 408.0 / 2.0;
    let mut out = Vec::new();
    if !s.connected {
        out.push(photo(photos, colour, "disconnect", cx, PH / 2.0 + 4.0, PH - 8.0, 0.55, scale));
        return (out, Vec::new());
    }
    let wear = |side| s.wear.get(&side).copied();
    let out_of_case = |w: Option<u8>| matches!(w, Some(OUT_OF_EAR) | Some(IN_EAR));
    let split = out_of_case(wear(1)) || out_of_case(wear(2));
    if split {
        out.push(photo(photos, colour, "box", cx, PH / 2.0 + 14.0, 86.0, 1.0, scale));
        for (side, kind, x) in [(1u8, "left", cx - D), (2, "right", cx + D)] {
            if out_of_case(wear(side)) {
                let op = if wear(side) == Some(OUT_OF_EAR) { 0.45 } else { 1.0 };
                out.push(photo(photos, colour, kind, x, PH / 2.0 + 2.0, 134.0, op, scale));
            }
        }
    } else {
        out.push(photo(photos, colour, "device", cx, PH / 2.0 + 2.0, PH - 4.0, 1.0, scale));
    }
    let case = s.battery.get(&3).copied().unwrap_or((None, false));
    let cols: Vec<(u8, f32)> = if case.0.is_some() {
        vec![(1, cx - D), (3, cx), (2, cx + D)]
    } else {
        let d = if split { D } else { 84.0 };
        vec![(1, cx - d), (2, cx + d)]
    };
    let readings = cols
        .into_iter()
        .map(|(side, x)| {
            let (lvl, chg) = s.battery.get(&side).copied().unwrap_or((None, false));
            let caption = if side == 3 {
                if chg { "Case, charging".to_string() } else { "Case".to_string() }
            } else {
                let name = if side == 1 { "Left" } else { "Right" };
                match wear_text(wear(side)) {
                    Some(t) => format!("{name}, {t}"),
                    None => name.to_string(),
                }
            };
            Reading {
                x,
                known: lvl.is_some(),
                value: lvl.map(|v| v.to_string()).unwrap_or_default().into(),
                low: lvl.is_some_and(|v| v <= 20),
                charging: chg,
                caption: caption.into(),
            }
        })
        .collect();
    (out, readings)
}

pub fn entry(text: &str, checked: bool, enabled: bool) -> MenuEntry {
    MenuEntry { text: text.into(), checked, enabled, submenu: false, separator: false }
}

pub fn separator() -> MenuEntry {
    MenuEntry { text: SharedString::new(), checked: false, enabled: false, submenu: false, separator: true }
}

pub struct Extra {
    pub colour: u8,
    pub find_on: bool,
    pub scale: f32,
}

pub fn warn_hd_sound(w: &MainWindow, on: bool) {
    w.set_dialog_title(if on { "Turn on HD sound?" } else { "Turn off HD sound?" }.into());
    w.set_dialog_text("Changing HD sound can disconnect your earbuds and interrupt music or calls. If they don’t reconnect automatically, reconnect them in Bluetooth settings.".into());
    w.set_dialog_open(true);
}

pub fn open_eq(w: &MainWindow, s: &State) -> Option<()> {
    let id = s.eq_preset?;
    let (name, raw) = s.custom_eqs.get(&id)?;
    let bands = proto::eq_bands(raw)?;
    if !s.connected || bands.len() != 6 || raw[1..3] != [0xfa, 6] { return None; }
    w.set_edit_id(id as i32);
    w.set_edit_name(name.as_str().into());
    w.set_gain_limit(raw[2] as i32);
    w.set_frequencies(model(bands.iter().map(|(hz, _)| SharedString::from(hz.to_string())).collect()));
    w.set_gains(model(bands.iter().map(|(_, g)| *g as i32).collect()));
    w.set_page(3);
    Some(())
}

pub fn render(w: &MainWindow, s: &State, photos: &mut Photos, x: &Extra) {
    let en = s.connected;
    w.set_air6(s.is_air6());
    w.set_connected(en);
    w.set_name(s.name.as_str().into());
    w.set_firmware(s.firmware.as_str().into());

    let colour = if s.is_air6() { crate::photos::AIR6_SILVER } else { x.colour };
    let (ph, rd) = case_view(s, photos, colour, x.scale);
    w.set_photos(model(ph));
    w.set_readings(model(rd));

    let key = if en { noise_key(s) } else { None };
    w.set_noise(noise_index(key));
    let wears = [s.wear.get(&1).copied(), s.wear.get(&2).copied()];
    let no_ear = en && wears.iter().any(|w| w.is_some()) && !wears.contains(&Some(IN_EAR));
    w.set_noise_enabled(en && !no_ear);
    w.set_noise_hint(no_ear);

    let dyn_on = !s.is_air6() && s.misc.get(&proto::MISC_DYNAUDIO).copied().unwrap_or(false);
    w.set_bass_on(s.misc.get(&proto::MISC_DYNAUDIO).copied().unwrap_or(false));
    w.set_bass_value(s.bass.unwrap_or_default() as i32);
    w.set_bass_known(s.bass.is_some());
    w.set_audio_locator(cfg!(windows) && s.is_air6());
    w.set_locator_ready(s.can_locate());
    w.set_fit_ready(s.is_air6() && en && wears == [Some(IN_EAR); 2]);
    w.set_dynamic(dyn_on);
    w.set_dynamic_enabled(en && s.misc.contains_key(&proto::MISC_DYNAUDIO));
    let eqs = eq_items(s);
    let cur = if en { s.eq_preset.and_then(|p| eqs.iter().position(|(k, _)| *k == p)) } else { None };
    w.set_eq_items(model(eqs.into_iter().map(|(_, n)| SharedString::from(n)).collect()));
    w.set_can_edit(s.is_air6() && en && s.eq_preset.and_then(|id| s.custom_eqs.get(&id)).is_some_and(|(_, raw)| {
        proto::eq_bands(raw).is_some_and(|b| b.len() == 6 && raw[1..3] == [0xfa, 6])
    }));
    let missing = en && s.is_air6() && s.custom_eqs.is_empty();
    w.set_loading_eq(missing && s.preset_read == proto::PresetRead::Loading);
    w.set_missing_eq(missing && s.preset_read != proto::PresetRead::Loading);
    w.set_empty_eq(missing && s.preset_read == proto::PresetRead::Received);
    if !en && w.get_page() == 3 { w.set_page(0); }
    w.set_eq_current(cur.map_or(-1, |i| i as i32));
    w.set_eq_enabled(en && s.eq_preset.is_some());
    w.set_bands(model(proto::BANDS.iter().map(|(b, _)| s.bands.get(b).copied().unwrap_or(0).clamp(-5, 5) as i32).collect()));
    w.set_bands_enabled(model(proto::BANDS.iter().map(|(b, _)| en && s.bands.contains_key(b)).collect()));

    let tiles = TILES
        .iter()
        .map(|t| {
            let (known, on) = match t.misc {
                Some(m) => (s.misc.contains_key(&m), s.misc.get(&m).copied().unwrap_or(false)),
                None => (s.vol_boost.is_some(), s.vol_boost.unwrap_or(false)),
            };
            TileData { caption: t.caption.into(), tip: t.tip.into(), on, enabled: en && known }
        })
        .collect();
    w.set_tiles(model(tiles));
    w.set_multi(s.misc.get(&proto::MISC_MULTIPOINT).copied().unwrap_or(false));
    w.set_multi_enabled(en && s.misc.contains_key(&proto::MISC_MULTIPOINT));

    for side in [proto::SIDE_LEFT, proto::SIDE_RIGHT] {
        let rows: Vec<TouchData> = proto::GESTURES
            .iter()
            .map(|(g, name)| {
                let code = s.touch.get(&(side, *g)).copied();
                let action = match code {
                    Some(c) => proto::action_name(c, s.is_air6()).map(str::to_string).unwrap_or_else(|| format!("Action 0x{c:02X}")),
                    None => String::new(),
                };
                TouchData { gesture: (*name).into(), action: action.into(), enabled: en && code.is_some() }
            })
            .collect();
        if side == proto::SIDE_LEFT {
            w.set_touch_left(model(rows));
        } else {
            w.set_touch_right(model(rows));
        }
    }
    let buds = ["left", "right"].map(|k| photo(photos, colour, k, 186.0 / 2.0 + 6.0, 12.0 + 60.0, 116.0, 1.0, x.scale));
    w.set_bud_photos(model(buds.to_vec()));

    let devs = s
        .devices
        .iter()
        .map(|d| DeviceData {
            name: if d.is_self { format!("{} (this PC)", d.name) } else { d.name.clone() }.into(),
            pc: d.is_self,
            connected: d.connected,
        })
        .collect();
    w.set_devices(model(devs));
    w.set_devices_empty(if en { "No devices reported." } else { "Connect the buds to see their devices." }.into());

    let mut colour_entry = entry("Buds colour", false, true);
    colour_entry.submenu = true;
    let find = entry("Find buds", x.find_on, en);
    w.set_overflow_entries(model(if s.is_air6() { vec![find] } else { vec![colour_entry, find] }));
    w.set_colour_entries(model(COLOURS.iter().map(|(id, n)| entry(n, *id == x.colour, true)).collect()));
}

pub fn wave_path_for(s: &State) -> String {
    let (a0, a1) = wave_amp(if s.connected { noise_key(s) } else { None });
    wave_path(a0, a1)
}

#[test]
fn air6_timeout_exposes_slots_without_inventing_gains() {
    let mut s = State {
        name: "realme Buds Air6".into(), firmware: "1.1.0.71".into(),
        preset_read: proto::PresetRead::Failed, ..Default::default()
    };
    assert_eq!(&eq_items(&s)[4..], &[(4, "Custom1".to_string()), (5, "Custom2".to_string())]);
    assert!(s.custom_eqs.is_empty());
    s.preset_read = proto::PresetRead::Received;
    assert_eq!(eq_items(&s).len(), 4);
    s.preset_read = proto::PresetRead::Failed;
    s.name = "realme Buds Air7".into();
    assert_eq!(eq_items(&s).len(), 4);
}
