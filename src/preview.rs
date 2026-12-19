//! `--preview <dir> [--scale N] [--no-assets]`: render the window for fake states to PNG through
//! the same Slint components and view code, with no Bluetooth.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::ComponentHandle;

use crate::photos::{Photos, COLOURS, DEFAULT_COLOUR};
use crate::proto::{self, Device, State};
use crate::view::{self, Extra};
use crate::MainWindow;

struct PreviewPlatform {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for PreviewPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

fn base_state() -> State {
    let mut s = State { connected: true, name: "realme Buds Air7".into(), firmware: "1.1.0.66".into(), ..Default::default() };
    s.battery = [(1, (Some(100), false)), (2, (Some(86), false)), (3, (Some(64), false))].into();
    s.wear = [(1, 3), (2, 3)].into();
    s.anc_mode = Some(proto::ANC_ON);
    s.anc_level = Some(0x10);
    s.anc_cycle = Some(0x0a);
    s.misc = [(0x18, true), (0x06, false), (0x11, true), (0x04, true), (0x08, false), (0x1d, false)].into();
    s.bands = [(1, 0), (2, 2), (3, -3)].into();
    s.eq_preset = Some(1);
    s.vol_boost = Some(false);
    s.custom_eqs = [(4, ("Custom1".to_string(), Vec::new()))].into();
    s.touch = [((2, 0x201), 1), ((2, 0x301), 6), ((2, 0x401), 8), ((1, 0x201), 1), ((1, 0x301), 5), ((1, 0x401), 8)].into();
    s.devices = vec![
        Device { mac: String::new(), name: "MOMO".into(), connected: true, is_self: true },
        Device { mac: String::new(), name: "Phone".into(), connected: false, is_self: false },
    ];
    s
}

fn states() -> Vec<(&'static str, State)> {
    let s = base_state();
    let mut v = vec![("both_in_ear", s.clone())];
    let mut t = s.clone();
    t.name = "realme Buds Air6".into();
    t.firmware = "1.1.0.71".into();
    t.misc.insert(proto::MISC_DYNAUDIO, true);
    t.bass = Some(-1);
    t.touch.insert((1, 0x301), 0x0d);
    let mut raw = vec![1, 250, 6, 5, 7];
    raw.extend_from_slice(b"Custom2");
    raw.push(6);
    for (hz, gain) in [(62u16, 3), (250, 1), (1000, 0), (4000, 2), (8000, 3), (16000, 1)] {
        raw.extend_from_slice(&hz.to_le_bytes());
        raw.push(gain);
    }
    t.custom_eqs.insert(5, ("Custom2".into(), raw));
    t.eq_preset = Some(5);
    t.preset_read = proto::PresetRead::Received;
    let mut pending = t.clone();
    pending.custom_eqs.clear();
    pending.preset_read = proto::PresetRead::Loading;
    v.push(("air6_loading", pending.clone()));
    pending.preset_read = proto::PresetRead::Failed;
    v.push(("air6_retry", pending));
    v.push(("air6", t));
    let mut t = s.clone();
    t.wear = [(1, 0), (2, 0)].into();
    t.battery = [(1, (Some(74), true)), (2, (Some(71), true)), (3, (Some(52), true))].into();
    v.push(("both_in_case_charging", t));
    let mut t = s.clone();
    t.wear = [(1, 3), (2, 1)].into();
    t.battery = [(1, (Some(62), false)), (2, (Some(18), false)), (3, (Some(40), false))].into();
    t.anc_mode = Some(proto::ANC_TRANSPARENCY);
    v.push(("one_out_low", t));
    let mut t = s.clone();
    t.misc.insert(proto::MISC_DYNAUDIO, true);
    t.anc_level = Some(0x20);
    v.push(("dynamic_audio", t));
    let mut t = s.clone();
    t.wear = [(1, 0), (2, 1)].into();
    t.battery = [(1, (Some(55), true)), (2, (Some(60), false)), (3, (None, false))].into();
    t.misc.insert(proto::MISC_DYNAUDIO, true);
    v.push(("no_ear_no_case_dynamic", t));
    let mut t = s.clone();
    t.battery = [(1, (None, false)), (2, (Some(40), false))].into();
    t.wear.clear();
    t.vol_boost = None;
    t.misc.remove(&proto::MISC_HIRES);
    v.push(("unknowns", t));
    v.push(("disconnected", State { name: "realme Buds Air7".into(), ..Default::default() }));
    v
}

pub fn run(dir: &Path, scale: f32, no_assets: bool) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(PreviewPlatform { window: window.clone(), clock: clock.clone() }))
        .map_err(|e| format!("{e:?}"))?;
    let ui = MainWindow::new().map_err(|e| e.to_string())?;
    crate::fonts::apply(&ui.global::<crate::Theme>());
    let mut photos = if no_assets { Photos::none() } else { Photos::new(crate::photos::find_assets()) };
    let tag = if no_assets { "_fallback" } else { "" };
    let mut extra = Extra { colour: DEFAULT_COLOUR, find_on: false, scale };

    let shot = |name: &str| -> Result<(), String> {
        // let every animation finish
        clock.set(clock.get() + Duration::from_secs(1));
        slint::platform::update_timers_and_animations();
        let h = ui.get_home_h().clamp(600.0, 760.0);
        let (pw, ph) = ((440.0 * scale).round() as u32, (h * scale).round() as u32);
        window.set_size(slint::PhysicalSize::new(pw, ph));
        clock.set(clock.get() + Duration::from_secs(1));
        slint::platform::update_timers_and_animations();
        let mut buf = vec![PremultipliedRgbaColor::default(); (pw * ph) as usize];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, pw as usize);
        });
        // The first layout positions the EQ indicator and starts its animation.
        clock.set(clock.get() + Duration::from_secs(1));
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(&mut buf, pw as usize); });
        let path = dir.join(format!("{name}{tag}.png"));
        let (mut br, mut bg, mut bb) = (0u8, 0u8, 0u8);
        let mut rgb = Vec::with_capacity(buf.len() * 3);
        for p in &buf {
            rgb.extend_from_slice(&[p.red, p.green, p.blue]);
            br = br.max(p.red);
            bg = bg.max(p.green);
            bb = bb.max(p.blue);
        }
        let f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), pw, ph);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(&rgb)).map_err(|e| e.to_string())?;
        println!("{}  brightest R{br} G{bg} B{bb}  home height {}", path.display(), ui.get_home_h());
        Ok(())
    };

    for (name, s) in states() {
        view::render(&ui, &s, &mut photos, &extra);
        ui.set_wave(view::wave_path_for(&s).into());
        ui.set_page(0);
        shot(name)?;
        if name == "air6" {
            // Click the dots and the actual menu row. Never trigger audio in previews.
            let requests = Rc::new(Cell::new(0));
            let count = requests.clone();
            ui.on_find_requested(move || count.set(count.get() + 1));
            let click = |x, y| {
                let position = slint::LogicalPosition::new(x, y);
                let button = slint::platform::PointerEventButton::Left;
                window.dispatch_event(WindowEvent::PointerPressed { position, button });
                window.dispatch_event(WindowEvent::PointerReleased { position, button });
            };
            let decision = Rc::new(Cell::new(None));
            let answer = decision.clone();
            ui.on_dialog_answered(move |yes| answer.set(Some(yes)));
            let weak = ui.as_weak();
            ui.on_tile_clicked(move |i| {
                if view::TILES[i as usize].misc == Some(proto::MISC_HIRES) {
                    view::warn_hd_sound(&weak.unwrap(), false);
                }
            });
            click(220.0, ui.get_tiles_y() + 24.0);
            if !ui.get_dialog_open() { return Err("Missing HD sound warning".into()); }
            shot("air6_hd_warning")?;
            window.dispatch_event(WindowEvent::KeyPressed { text: slint::platform::Key::Escape.into() });
            window.dispatch_event(WindowEvent::KeyReleased { text: slint::platform::Key::Escape.into() });
            if ui.get_dialog_open() || decision.get() != Some(false) {
                return Err("Escape must cancel the HD sound change".into());
            }
            click(410.0, 22.0);
            shot("air6_more")?;
            click(340.0, 60.0);
            if requests.get() != 1 || (ui.get_audio_locator() && ui.get_page() != 5)
                || ui.get_locating() || ui.get_dialog_open() {
                return Err("Find buds menu navigation failed".into());
            }
            view::open_eq(&ui, &s).unwrap();
            shot("air6_eq")?;
            // Exercise the actual slider, its draft model and the Save callback offline.
            if (scale - 1.0).abs() < f32::EPSILON {
                use slint::Model;
                let saved = Rc::new(Cell::new(None));
                let result = saved.clone();
                let weak = ui.as_weak();
                ui.on_save_eq(move || result.set(weak.unwrap().get_gains().row_data(0)));
                for (x, y) in [(224.0, 126.0), (315.0, 520.0)] {
                    let position = slint::LogicalPosition::new(x, y);
                    let button = slint::platform::PointerEventButton::Left;
                    window.dispatch_event(WindowEvent::PointerPressed { position, button });
                    window.dispatch_event(WindowEvent::PointerReleased { position, button });
                }
                if saved.get() != Some(0) {
                    return Err(format!("EQ slider save mismatch: {:?}", saved.get()));
                }
            }
            ui.set_page(5);
            ui.set_locator_ready(true);
            shot("air6_find")?;
            ui.invoke_confirm_locator();
            shot("air6_warning")?;
            ui.set_dialog_open(false);
            ui.set_page(4);
            ui.set_fit_status("Left · Good seal     Right · Good seal".into());
            shot("air6_fit")?;
            ui.set_page(1);
            shot("air6_buttons")?;
            let entries: Vec<_> = proto::gesture_actions(0x301, true).iter()
                .map(|&c| view::entry(proto::action_name(c, true).unwrap(), c == 13, true)).collect();
            ui.set_touch_entries(slint::ModelRc::new(slint::VecModel::from(entries)));
            let position = slint::LogicalPosition::new(80.0, 277.0);
            let button = slint::platform::PointerEventButton::Left;
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
            shot("air6_menu")?;
            ui.set_touch_visible(false);
        }
    }
    let base = base_state();
    view::render(&ui, &base, &mut photos, &extra);
    ui.set_wave(view::wave_path_for(&base).into());
    for (page, name) in [(1, "buttons"), (2, "devices")] {
        ui.set_page(page);
        shot(name)?;
    }
    ui.set_page(0);
    for (id, cname) in COLOURS {
        extra.colour = id;
        view::render(&ui, &base, &mut photos, &extra);
        shot(&format!("colour_{}", cname.to_lowercase()))?;
        let mut t = base.clone();
        t.wear = [(1, 3), (2, 1)].into();
        view::render(&ui, &t, &mut photos, &extra);
        shot(&format!("colour_{}_split", cname.to_lowercase()))?;
    }
    extra.colour = DEFAULT_COLOUR;
    view::render(&ui, &base, &mut photos, &extra);
    ui.invoke_open_overflow();
    shot("menu")?;
    ui.set_show_colours(true);
    shot("menu_colour")?;
    // close the popups by recreating nothing: a click outside closes them
    window.dispatch_event(WindowEvent::PointerPressed { position: slint::LogicalPosition::new(5.0, 500.0), button: slint::platform::PointerEventButton::Left });
    window.dispatch_event(WindowEvent::PointerReleased { position: slint::LogicalPosition::new(5.0, 500.0), button: slint::platform::PointerEventButton::Left });
    window.dispatch_event(WindowEvent::PointerPressed { position: slint::LogicalPosition::new(5.0, 500.0), button: slint::platform::PointerEventButton::Left });
    window.dispatch_event(WindowEvent::PointerReleased { position: slint::LogicalPosition::new(5.0, 500.0), button: slint::platform::PointerEventButton::Left });
    // the changed paths: rail selection, dynamic audio on, another EQ
    let mut t = base.clone();
    t.anc_mode = Some(proto::ANC_TRANSPARENCY);
    t.misc.insert(proto::MISC_DYNAUDIO, true);
    t.eq_preset = Some(2);
    view::render(&ui, &t, &mut photos, &extra);
    ui.set_wave(view::wave_path_for(&t).into());
    shot("after_change")?;
    ui.set_dialog_title("Volume enhancer".into());
    ui.set_dialog_text("Listening at high volume can damage your hearing. Turn on the volume enhancer anyway?".into());
    ui.set_dialog_open(true);
    shot("dialog")?;
    Ok(())
}
