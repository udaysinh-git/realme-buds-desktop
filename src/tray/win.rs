//! Windows tray: tray-icon for the icon and clicks. The right-click menu is drawn by the app
//! (TrayMenu in app.slint) so it follows the dark palette and the brightness cap.

use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Emit, Tray, TrayEvent, TrayModel};

pub struct WinTray {
    icon: TrayIcon,
    last: Option<TrayModel>,
}

impl WinTray {
    pub fn new(emit: Emit) -> Option<Self> {
        let m = TrayModel::from_state(&Default::default());
        let icon = TrayIconBuilder::new()
            .with_icon(Icon::from_rgba(m.icon(32), 32, 32).ok()?)
            .with_tooltip(m.tooltip())
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button, button_state: MouseButtonState::Up, position, .. } = e {
                match button {
                    MouseButton::Left => emit(TrayEvent::Toggle),
                    MouseButton::Right => emit(TrayEvent::Menu { x: position.x as i32, y: position.y as i32 }),
                    _ => {}
                }
            }
        }));
        Some(WinTray { icon, last: None })
    }
}

impl Tray for WinTray {
    fn update(&mut self, m: &TrayModel) {
        let icon_changed = self.last.as_ref().is_none_or(|l| l.connected != m.connected || l.low != m.low);
        if icon_changed {
            if let Ok(i) = Icon::from_rgba(m.icon(32), 32, 32) {
                let _ = self.icon.set_icon(Some(i));
            }
        }
        if self.last.as_ref().is_none_or(|l| l.status != m.status || l.connected != m.connected) {
            let _ = self.icon.set_tooltip(Some(m.tooltip()));
        }
        self.last = Some(m.clone());
    }
}
