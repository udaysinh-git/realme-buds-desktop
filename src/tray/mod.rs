//! Tray icon behind one small trait: tray-icon on Windows and macOS, ksni (D-Bus
//! StatusNotifierItem, no GTK) on Linux.

use std::sync::Arc;

use crate::proto::State;
use crate::raster;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[derive(Clone, Debug)]
pub enum TrayEvent {
    /// left click: show or hide the window
    Toggle,
    /// right click on Windows, at a physical screen position: the app draws its own menu there
    Menu { x: i32, y: i32 },
    Noise(u8),
    Game(bool),
    // sent by the native menus on Linux and macOS; Windows opens through its own menu window
    #[cfg_attr(windows, allow(dead_code))]
    Open,
    Quit,
}

pub type Emit = Arc<dyn Fn(TrayEvent) + Send + Sync>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayModel {
    pub connected: bool,
    pub low: bool,
    /// "L 100%   R 86%   Case 64%" or "Not connected"
    pub status: String,
    pub noise: Option<u8>,
    pub game: bool,
}

impl TrayModel {
    pub fn from_state(s: &State) -> Self {
        if !s.connected {
            return TrayModel { status: "Not connected".into(), ..Default::default() };
        }
        let lv: Vec<Option<u8>> = [1u8, 2].iter().map(|i| s.battery.get(i).and_then(|b| b.0)).collect();
        let mut status = ["L", "R"]
            .iter()
            .zip(&lv)
            .map(|(n, v)| match v {
                Some(v) => format!("{n} {v}%"),
                None => format!("{n} unknown"),
            })
            .collect::<Vec<_>>()
            .join("   ");
        if let Some(case) = s.battery.get(&3).and_then(|b| b.0) {
            status += &format!("   Case {case}%");
        }
        TrayModel {
            connected: true,
            low: lv.iter().any(|v| v.is_some_and(|v| v <= 20)),
            status,
            noise: crate::view::noise_key(s),
            game: s.misc.get(&crate::proto::MISC_GAME).copied().unwrap_or(false),
        }
    }

    pub fn tooltip(&self) -> String {
        if self.connected {
            format!("Unlinked\n{}", self.status)
        } else {
            "Unlinked: not connected".into()
        }
    }

    /// Straight RGBA, `size` square: the headphone in text colour (faint when not connected),
    /// with an amber dot when a bud is at 20% or lower.
    pub fn icon(&self, size: usize) -> Vec<u8> {
        let ink = if self.connected { raster::hex(0xcdc8bf) } else { raster::hex(0x655f58) };
        let dot = (self.connected && self.low).then(|| raster::hex(0xc8965a));
        raster::tray_icon(size, ink, dot)
    }
}

pub trait Tray {
    fn update(&mut self, m: &TrayModel);
}

/// Create the tray icon. Call on the main thread once the event loop runs.
pub fn create(emit: Emit) -> Option<Box<dyn Tray>> {
    #[cfg(windows)]
    return win::WinTray::new(emit).map(|t| Box::new(t) as Box<dyn Tray>);
    #[cfg(target_os = "macos")]
    return mac::MacTray::new(emit).map(|t| Box::new(t) as Box<dyn Tray>);
    #[cfg(target_os = "linux")]
    return linux::SniTray::new(emit).map(|t| Box::new(t) as Box<dyn Tray>);
}
