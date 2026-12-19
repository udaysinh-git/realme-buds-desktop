//! The app on the main thread: tray, Bluetooth handle and the State. The window (and everything it
//! draws with) exists only while it is open.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::bt::{self, Cmd};
use crate::photos::{self, Photos, COLOURS};
use crate::proto::{self, State};
use crate::tray::{self, Tray, TrayEvent, TrayModel};
use crate::view::{self, Extra, NOISE_STOPS, TILES};
use crate::{config, fonts, MainWindow, TrayMenu};

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app if it is not already borrowed (re-entrant calls are dropped).
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Post `f` to the main thread from any thread.
pub fn post(f: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        with(f);
    });
}

enum Pending {
    HdSound(bool),
    VolBoost,
    Find,
}

struct Wave {
    from: (f32, f32),
    to: (f32, f32),
    now: (f32, f32),
    start: Instant,
    timer: Timer,
}

pub struct App {
    state: State,
    colour: u8,
    find_on: bool,
    locator_cancel: Option<std::sync::mpsc::Sender<()>>,
    locator_generation: u64,
    locator_check: Timer,
    locator_watch: Timer,
    bt: bt::Handle,
    tray: Option<Box<dyn Tray>>,
    tray_model: TrayModel,
    win: Option<MainWindow>,
    menu: Option<TrayMenu>,
    photos: Photos,
    wave: Wave,
    fit_timer: Timer,
    pending: Option<Pending>,
    touch: (u8, u16),
}

pub fn init(hidden: bool) {
    let bt = bt::start(|s| post(move |a| a.on_state(s)));
    let wave = Wave { from: (0.6, 0.6), to: (0.6, 0.6), now: (0.6, 0.6), start: Instant::now(), timer: Timer::default() };
    let app = App {
        state: State::default(),
        colour: config::colour(),
        find_on: false,
        locator_cancel: None,
        locator_generation: 0,
        locator_check: Timer::default(),
        locator_watch: Timer::default(),
        bt,
        tray: None,
        tray_model: TrayModel::default(),
        win: None,
        menu: None,
        photos: Photos::new(photos::find_assets()),
        wave,
        fit_timer: Timer::default(),
        pending: None,
        touch: (0, 0),
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    // the tray needs a running event loop on macOS, so create it from inside the loop
    let _ = slint::invoke_from_event_loop(move || {
        let emit: tray::Emit = Arc::new(|e| post(move |a| a.on_tray(e)));
        let t = tray::create(emit);
        with(|a| {
            a.tray = t;
            a.update_tray(true);
            if !hidden {
                a.open();
            }
        });
    });
}

impl App {
    fn send(&self, c: Cmd) {
        self.bt.send(c);
    }

    // window ---------------------------------------------------------------
    pub fn open(&mut self) {
        if let Some(w) = &self.win {
            let _ = w.show();
            raise(w);
            return;
        }
        let w = match MainWindow::new() {
            Ok(w) => w,
            Err(_) => return,
        };
        fonts::apply(&w.global::<crate::Theme>());
        w.set_win_icon(window_icon());
        wire(&w);
        w.window().on_close_requested(|| {
            post(|a| a.close());
            slint::CloseRequestResponse::HideWindow
        });
        self.win = Some(w);
        self.render();
        if let Some(w) = &self.win {
            let _ = w.show();
            after_show(w);
            raise(w);
        }
    }

    /// Closing drops the window, its renderer buffers and the decoded photos.
    pub fn close(&mut self) {
        self.pending = None;
        self.stop_locator("Stopped");
        self.stop_fit("Stopped");
        if let Some(w) = self.win.take() {
            let _ = w.hide();
        }
        self.wave.timer.stop();
        self.photos.clear();
    }

    fn toggle(&mut self) {
        if self.win.as_ref().is_some_and(|w| w.window().is_visible()) {
            self.close();
        } else {
            self.open();
        }
    }

    fn scale(&self) -> f32 {
        self.win.as_ref().map_or(1.0, |w| w.window().scale_factor())
    }

    pub fn render(&mut self) {
        let scale = self.scale();
        let Some(w) = self.win.as_ref().map(|w| w.clone_strong()) else { return };
        let extra = Extra { colour: self.colour, find_on: self.find_on, scale };
        view::render(&w, &self.state, &mut self.photos, &extra);
        let target = view::wave_amp(if self.state.connected { view::noise_key(&self.state) } else { None });
        self.wave_to(target);
        w.set_wave(view::wave_path(self.wave.now.0, self.wave.now.1).into());
    }

    pub fn rescale(&mut self) {
        self.photos.clear();
        self.render();
    }

    /// Ease the wave to a new amplitude over 220 ms, then stop the timer.
    fn wave_to(&mut self, target: (f32, f32)) {
        if target == self.wave.to && (self.wave.timer.running() || self.wave.now == target) {
            return;
        }
        self.wave.from = self.wave.now;
        self.wave.to = target;
        self.wave.start = Instant::now();
        if self.win.is_none() {
            self.wave.now = target;
            return;
        }
        self.wave.timer.start(TimerMode::Repeated, Duration::from_millis(16), || {
            with(|a| a.wave_step());
        });
    }

    fn wave_step(&mut self) {
        let t = (self.wave.start.elapsed().as_secs_f32() / 0.22).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        let (f, to) = (self.wave.from, self.wave.to);
        self.wave.now = (f.0 + (to.0 - f.0) * e, f.1 + (to.1 - f.1) * e);
        if t >= 1.0 {
            self.wave.now = to;
            self.wave.timer.stop();
        }
        if let Some(w) = &self.win {
            w.set_wave(view::wave_path(self.wave.now.0, self.wave.now.1).into());
        }
    }

    // state ----------------------------------------------------------------
    fn on_state(&mut self, s: State) {
        if s.is_air6() != self.state.is_air6() {
            self.pending = None;
            self.find_on = false;
            if let Some(w) = &self.win {
                w.set_page(0);
                w.set_dialog_open(false);
                w.set_touch_visible(false);
                w.set_find_menu_open(false);
            }
        }
        if let Some(Pending::HdSound(on)) = self.pending {
            if !s.connected || s.misc.get(&proto::MISC_HIRES) != Some(&!on) {
                self.pending = None;
                if let Some(w) = &self.win { w.set_dialog_open(false); }
            }
        }
        if !s.can_locate() {
            if let Some(w) = &self.win {
                if w.get_page() == 5 { w.set_dialog_open(false); }
            }
        }
        if self.locator_check.running() && s.wear_reads != self.state.wear_reads && s.can_locate() {
            self.locator_check.stop();
            self.play_locator();
        } else if !s.can_locate() && (self.locator_check.running() || self.locator_cancel.is_some()) {
            self.stop_locator("Check the earbuds before trying again.");
        }
        if !s.connected {
            self.find_on = false;
        }
        if self.fit_timer.running() {
            if !s.connected {
                self.stop_fit("Disconnected");
            } else if let Some(result) = s.fit {
                let label = |v| match v {
                    Some(1) => "Good seal",
                    Some(0) => "Average seal",
                    Some(6) => "Poor seal",
                    _ => "Try again",
                };
                self.stop_fit(&format!("Left · {}     Right · {}", label(result[0]), label(result[1])));
            }
        }
        self.state = s;
        self.render();
        self.update_tray(false);
        if self.menu.is_some() {
            self.fill_tray_menu();
        }
    }

    fn update_tray(&mut self, force: bool) {
        let m = TrayModel::from_state(&self.state);
        if force || m != self.tray_model {
            if let Some(t) = &mut self.tray {
                t.update(&m);
            }
            self.tray_model = m;
        }
    }

    // input ----------------------------------------------------------------
    fn stop_fit(&self, text: &str) {
        if self.fit_timer.running() {
            self.fit_timer.stop();
            self.send(Cmd::Fit(false));
            if let Some(w) = &self.win {
                w.set_fit_running(false);
                w.set_fit_status(text.into());
            }
        }
    }

    fn start_fit(&self) {
        let Some(w) = &self.win else { return };
        if !w.get_fit_ready() || self.fit_timer.running() { return; }
        w.set_fit_status("Testing both earbuds…".into());
        w.set_fit_running(true);
        self.send(Cmd::Fit(true));
        self.fit_timer.start(TimerMode::SingleShot, Duration::from_secs(15), || {
            with(|a| {
                a.send(Cmd::Fit(false));
                if let Some(w) = &a.win {
                    w.set_fit_status("No result. Adjust the earbuds and try again.".into());
                    w.set_fit_running(false);
                }
            });
        });
    }

    fn on_noise(&mut self, i: usize) {
        let code = NOISE_STOPS[i].0;
        self.wave_to(view::wave_amp(Some(code)));
        self.send(Cmd::SetAnc(code));
    }

    fn on_tile(&mut self, i: usize) {
        let Some(w) = self.win.as_ref().map(|w| w.clone_strong()) else { return };
        let tiles = w.get_tiles();
        let Some(mut t) = tiles.row_data(i) else { return };
        let on = !t.on;
        match TILES[i].misc {
            Some(proto::MISC_HIRES) if self.state.is_air6() => {
                self.pending = Some(Pending::HdSound(on));
                view::warn_hd_sound(&w, on);
                return;
            }
            None if on => {
                self.pending = Some(Pending::VolBoost);
                w.set_dialog_title("Volume enhancer".into());
                w.set_dialog_text("Listening at high volume can damage your hearing. Turn on the volume enhancer anyway?".into());
                w.set_dialog_open(true);
                return;
            }
            None => self.send(Cmd::SetVolBoost(false)),
            Some(m) => self.send(Cmd::SetMisc(m, on)),
        }
        t.on = on;
        tiles.set_row_data(i, t);
    }

    fn stop_locator(&mut self, status: &str) {
        self.locator_check.stop();
        self.locator_watch.stop();
        self.locator_generation = self.locator_generation.wrapping_add(1);
        if let Some(cancel) = self.locator_cancel.take() { let _ = cancel.send(()); }
        if let Some(w) = &self.win {
            w.set_locating(false);
            w.set_locator_status(status.into());
        }
    }

    fn request_locator(&mut self, start: bool) {
        if !start {
            self.stop_locator("Stopped");
            return;
        }
        let Some(w) = &self.win else { return };
        if w.get_page() != 5 || !self.state.can_locate() || w.get_locating() { return; }
        w.set_locating(true);
        w.set_locator_status("Checking wear sensors…".into());
        self.locator_check.start(TimerMode::SingleShot, Duration::from_secs(3), || {
            with(|a| a.stop_locator("No sensor response. Try again."));
        });
        self.send(Cmd::CheckWear);
    }

    fn play_locator(&mut self) {
        #[cfg(windows)]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            self.locator_cancel = Some(tx);
            let generation = self.locator_generation;
            let reads = Cell::new(self.state.wear_reads);
            self.locator_watch.start(TimerMode::Repeated, Duration::from_secs(1), move || {
                with(|a| {
                    if a.state.wear_reads == reads.get() {
                        a.stop_locator("Lost wear sensor response.");
                    } else {
                        reads.set(a.state.wear_reads);
                        a.send(Cmd::CheckWear);
                    }
                });
            });
            if let Some(w) = &self.win { w.set_locator_status("Playing through Air6 headphones…".into()); }
            std::thread::spawn(move || {
                let result = crate::locator::play(rx);
                post(move |a| {
                    if a.locator_generation == generation {
                        a.stop_locator(result.err().unwrap_or("Finished. You can play it again."));
                    }
                });
            });
        }
    }

    fn on_find(&mut self) {
        if cfg!(windows) && self.state.is_air6() {
            self.send(Cmd::CheckWear);
            return;
        }
        let on = !self.find_on;
        if on && self.state.wear.values().any(|v| *v == view::IN_EAR) {
            if let Some(w) = &self.win {
                self.pending = Some(Pending::Find);
                w.set_dialog_title("Find buds".into());
                w.set_dialog_text("A bud is in your ear and the tone is loud. Play it anyway?".into());
                w.set_dialog_open(true);
            }
            return;
        }
        self.find_on = on;
        self.send(Cmd::Find(on));
        self.render();
    }

    fn on_dialog(&mut self, yes: bool) {
        match (self.pending.take(), yes) {
            (Some(Pending::HdSound(on)), true)
                if self.state.connected && self.state.misc.get(&proto::MISC_HIRES) == Some(&!on) =>
            {
                self.send(Cmd::SetMisc(proto::MISC_HIRES, on));
            }
            (Some(Pending::VolBoost), true) => {
                if let Some(w) = &self.win {
                    let tiles = w.get_tiles();
                    if let Some(mut t) = tiles.row_data(2) {
                        t.on = true;
                        tiles.set_row_data(2, t);
                    }
                }
                self.send(Cmd::SetVolBoost(true));
            }
            (Some(Pending::Find), true) => {
                self.find_on = true;
                self.send(Cmd::Find(true));
                self.render();
            }
            _ => {}
        }
    }

    fn on_colour(&mut self, i: usize) {
        if let Some((id, _)) = COLOURS.get(i) {
            self.colour = *id;
            config::set_colour(*id);
            self.render();
        }
    }

    fn on_touch_open(&mut self, side: usize, row: usize) {
        let side = if side == 0 { proto::SIDE_LEFT } else { proto::SIDE_RIGHT };
        let gesture = proto::GESTURES[row].0;
        self.touch = (side, gesture);
        let cur = self.state.touch.get(&(side, gesture)).copied();
        let entries: Vec<_> = proto::gesture_actions(gesture, self.state.is_air6())
            .iter()
            .map(|c| view::entry(proto::action_name(*c, self.state.is_air6()).unwrap_or(""), Some(*c) == cur, true))
            .collect();
        if let Some(w) = &self.win {
            w.set_touch_entries(ModelRc::from(std::rc::Rc::new(VecModel::from(entries))));
        }
    }

    fn on_touch_chosen(&mut self, i: usize) {
        let (side, gesture) = self.touch;
        if let Some(code) = proto::gesture_actions(gesture, self.state.is_air6()).get(i) {
            self.send(Cmd::SetTouch(side, gesture, *code));
        }
    }

    // tray -----------------------------------------------------------------
    fn on_tray(&mut self, e: TrayEvent) {
        match e {
            TrayEvent::Toggle => self.toggle(),
            TrayEvent::Open => self.open(),
            TrayEvent::Menu { x, y } => self.open_tray_menu(x, y),
            TrayEvent::Noise(code) => {
                if self.state.connected {
                    self.send(Cmd::SetAnc(code));
                }
            }
            TrayEvent::Game(on) => {
                if self.state.connected {
                    self.send(Cmd::SetMisc(proto::MISC_GAME, on));
                }
            }
            TrayEvent::Quit => {
                self.close();
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// Entries for the tray menu: status, the six noise stops, Game mode, Open, Quit.
    fn tray_entries(&self) -> Vec<crate::MenuEntry> {
        let m = &self.tray_model;
        let mut v = vec![view::entry(&m.status, false, false), view::separator()];
        for (code, label) in NOISE_STOPS {
            v.push(view::entry(label, m.connected && m.noise == Some(code), m.connected));
        }
        v.push(view::separator());
        v.push(view::entry("Game mode", m.game, m.connected));
        v.push(view::separator());
        v.push(view::entry("Open", false, true));
        v.push(view::entry("Quit", false, true));
        v
    }

    fn fill_tray_menu(&self) {
        if let Some(m) = &self.menu {
            m.set_entries(ModelRc::from(std::rc::Rc::new(VecModel::from(self.tray_entries()))));
        }
    }

    fn open_tray_menu(&mut self, x: i32, y: i32) {
        self.close_tray_menu();
        let Ok(m) = TrayMenu::new() else { return };
        fonts::apply(&m.global::<crate::Theme>());
        self.menu = Some(m);
        self.fill_tray_menu();
        let Some(m) = &self.menu else { return };
        m.on_activated(|i| {
            post(move |a| {
                a.close_tray_menu();
                a.on_tray_entry(i as usize);
            })
        });
        place_menu(m, x, y);
        let _ = m.show();
        menu_shown(m);
    }

    pub fn close_tray_menu(&mut self) {
        if let Some(m) = self.menu.take() {
            let _ = m.hide();
        }
    }

    fn on_tray_entry(&mut self, i: usize) {
        // 0 status, 1 separator, 2..8 noise stops, 8 separator, 9 game, 10 separator, 11 open, 12 quit
        match i {
            2..=7 => self.on_tray(TrayEvent::Noise(NOISE_STOPS[i - 2].0)),
            9 => self.on_tray(TrayEvent::Game(!self.tray_model.game)),
            11 => self.open(),
            12 => self.on_tray(TrayEvent::Quit),
            _ => {}
        }
    }
}

/// Connect the window's callbacks to the app.
fn wire(w: &MainWindow) {
    w.on_retry_eq(|| post(|a| a.send(Cmd::RetryEq)));
    w.on_refresh(|| post(|a| a.send(Cmd::Refresh)));
    w.on_noise_chosen(|i| post(move |a| a.on_noise(i as usize)));
    w.on_locator_request(|start| {
        with(|a| a.request_locator(start));
    });
    w.on_fit_request(|start| post(move |a| {
        if start { a.start_fit(); } else { a.stop_fit("Stopped"); }
    }));
    w.on_bass_toggled(|on| post(move |a| a.send(Cmd::SetMisc(proto::MISC_DYNAUDIO, on))));
    w.on_bass_released(|v| post(move |a| a.send(Cmd::SetBass(v as i8))));
    w.on_dynamic_toggled(|on| post(move |a| a.send(Cmd::SetDynamicAudio(on))));
    w.on_edit_eq(|| {
        with(|a| {
            if let Some(w) = &a.win { view::open_eq(w, &a.state); }
        });
    });
    w.on_save_eq(|| {
        with(|a| {
            let Some(w) = &a.win else { return };
            let gains = w.get_gains().iter().map(|g| g as i8).collect();
            a.send(Cmd::SaveEq(w.get_edit_id() as u8, gains));
        });
    });
    w.on_eq_chosen(|i| {
        post(move |a| {
            if let Some((id, _)) = view::eq_items(&a.state).get(i as usize) {
                a.send(Cmd::SetEq(*id));
            }
        })
    });
    w.on_band_released(|i, v| post(move |a| a.send(Cmd::SetBand(proto::BANDS[i as usize].0, v as i8))));
    w.on_tile_clicked(|i| post(move |a| a.on_tile(i as usize)));
    w.on_multi_toggled(|on| post(move |a| a.send(Cmd::SetMisc(proto::MISC_MULTIPOINT, on))));
    w.on_find_requested(|| post(|a| a.on_find()));
    w.on_colour_chosen(|i| post(move |a| a.on_colour(i as usize)));
    // synchronous: the menu entries must be in place before the popup shows
    w.on_touch_opened(|side, row| {
        with(|a| a.on_touch_open(side as usize, row as usize));
    });
    w.on_touch_chosen(|i| post(move |a| a.on_touch_chosen(i as usize)));
    w.on_dialog_answered(|yes| post(move |a| a.on_dialog(yes)));
}

fn window_icon() -> slint::Image {
    let m = TrayModel { connected: true, ..Default::default() };
    let px = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&m.icon(64), 64, 64);
    slint::Image::from_rgba8(px)
}

#[cfg(windows)]
fn hwnd(w: &slint::Window) -> Option<windows::Win32::Foundation::HWND> {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::WinitWindowAccessor;
    w.with_winit_window(|ww| match ww.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(windows::Win32::Foundation::HWND(h.hwnd.get() as *mut _)),
        _ => None,
    })
    .flatten()
}

fn raise(w: &MainWindow) {
    use slint::winit_030::WinitWindowAccessor;
    w.window().with_winit_window(|ww| ww.focus_window());
}

/// Dark title bar with page-coloured caption and text-coloured title (no pure white), and a
/// re-render when the window moves to a monitor with another scale.
fn after_show(w: &MainWindow) {
    use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
    #[cfg(windows)]
    if let Some(h) = hwnd(w.window()) {
        use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
        let set = |attr: i32, v: u32| unsafe {
            let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(attr), &v as *const u32 as *const _, 4);
        };
        set(20, 1); // immersive dark mode
        set(35, 0x00121314); // caption colour #141312 (COLORREF is 0x00BBGGRR)
        set(36, 0x00bfc8cd); // caption text #cdc8bf
    }
    w.window().on_winit_window_event(|_, e| {
        if let winit::event::WindowEvent::ScaleFactorChanged { .. } = e {
            post(|a| a.rescale());
        }
        EventResult::Propagate
    });
}

/// Put the tray menu at the cursor, inside the work area of that monitor.
fn place_menu(m: &TrayMenu, x: i32, y: i32) {
    let rows = m.get_entries().iter().filter(|e| !e.separator).count() as f32;
    let seps = m.get_entries().iter().filter(|e| e.separator).count() as f32;
    let (lw, lh) = (200.0, rows * 30.0 + seps * 9.0 + 10.0);
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
        unsafe {
            let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let s = dx as f32 / 96.0;
            let (w, h) = ((lw * s).round() as i32, (lh * s).round() as i32);
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut info);
            let r = info.rcWork;
            let px = x.min(r.right - w).max(r.left);
            let py = (y - h).max(r.top).min(r.bottom - h);
            m.window().set_position(slint::PhysicalPosition::new(px, py));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (lw, lh);
        m.window().set_position(slint::PhysicalPosition::new(x, y));
    }
}

/// The tray menu closes when it loses focus, like a native menu, and stays off the taskbar.
fn menu_shown(m: &TrayMenu) {
    use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
    #[cfg(windows)]
    if let Some(h) = hwnd(m.window()) {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetForegroundWindow, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW};
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize));
            let _ = SetForegroundWindow(h);
        }
    }
    m.window().with_winit_window(|ww| ww.focus_window());
    m.window().on_winit_window_event(|_, e| {
        match e {
            winit::event::WindowEvent::Focused(false) => post(|a| a.close_tray_menu()),
            winit::event::WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) =>
            {
                post(|a| a.close_tray_menu())
            }
            _ => {}
        }
        EventResult::Propagate
    });
}
