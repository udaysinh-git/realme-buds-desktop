//! macOS tray: tray-icon with a native menu (muda). Untested: built only in CI.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Emit, Tray, TrayEvent, TrayModel};
use crate::view::NOISE_STOPS;

pub struct MacTray {
    icon: TrayIcon,
    status: MenuItem,
    noise: Vec<(u8, CheckMenuItem)>,
    game: CheckMenuItem,
    game_on: Arc<AtomicBool>,
    last: Option<TrayModel>,
}

impl MacTray {
    pub fn new(emit: Emit) -> Option<Self> {
        let m = TrayModel::from_state(&Default::default());
        let menu = Menu::new();
        let status = MenuItem::with_id("status", &m.status, false, None);
        let _ = menu.append(&status);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let mut noise = Vec::new();
        for (code, label) in NOISE_STOPS {
            let item = CheckMenuItem::with_id(format!("noise:{code}"), label, false, false, None);
            let _ = menu.append(&item);
            noise.push((code, item));
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let game = CheckMenuItem::with_id("game", "Game mode", false, false, None);
        let _ = menu.append(&game);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&MenuItem::with_id("open", "Open", true, None));
        let _ = menu.append(&MenuItem::with_id("quit", "Quit", true, None));

        let icon = TrayIconBuilder::new()
            .with_icon(Icon::from_rgba(m.icon(32), 32, 32).ok()?)
            .with_tooltip(m.tooltip())
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        let e2 = emit.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                e2(TrayEvent::Toggle);
            }
        }));
        let game_on = Arc::new(AtomicBool::new(false));
        let g2 = game_on.clone();
        let on_menu: Arc<dyn Fn(MenuEvent) + Send + Sync> = Arc::new(move |e: MenuEvent| {
            let id = e.id.0.as_str();
            if let Some(code) = id.strip_prefix("noise:").and_then(|c| c.parse().ok()) {
                emit(TrayEvent::Noise(code));
            } else if id == "game" {
                emit(TrayEvent::Game(!g2.load(Ordering::SeqCst)));
            } else if id == "open" {
                emit(TrayEvent::Open);
            } else if id == "quit" {
                emit(TrayEvent::Quit);
            }
        });
        MenuEvent::set_event_handler(Some(on_menu));
        Some(MacTray { icon, status, noise, game, game_on, last: None })
    }
}

impl Tray for MacTray {
    fn update(&mut self, m: &TrayModel) {
        if self.last.as_ref().is_none_or(|l| l.connected != m.connected || l.low != m.low) {
            if let Ok(i) = Icon::from_rgba(m.icon(32), 32, 32) {
                let _ = self.icon.set_icon(Some(i));
            }
        }
        let _ = self.icon.set_tooltip(Some(m.tooltip()));
        self.status.set_text(&m.status);
        for (code, item) in &self.noise {
            item.set_enabled(m.connected);
            item.set_checked(m.connected && m.noise == Some(*code));
        }
        self.game.set_enabled(m.connected);
        self.game.set_checked(m.game);
        self.game_on.store(m.game, Ordering::SeqCst);
        self.last = Some(m.clone());
    }
}
