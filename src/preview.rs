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
