//! Linux tray: ksni, a pure D-Bus StatusNotifierItem, so no GTK. Untested: built only in CI.

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem};
use ksni::{Icon, MenuItem, ToolTip};

use super::{Emit, Tray, TrayEvent, TrayModel};
use crate::view::NOISE_STOPS;

struct Sni {
    model: TrayModel,
    emit: Emit,
}

impl ksni::Tray for Sni {
    fn id(&self) -> String {
        "unlinked".into()
    }

    fn title(&self) -> String {
        "Unlinked".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let size = 32usize;
        // ksni wants ARGB32 in network byte order
        let rgba = self.model.icon(size);
        let data = rgba.chunks(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
        vec![Icon { width: size as i32, height: size as i32, data }]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "Unlinked".into(), description: self.model.status.clone(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        (self.emit)(TrayEvent::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let m = &self.model;
        let selected = m.noise.and_then(|c| NOISE_STOPS.iter().position(|(k, _)| *k == c)).unwrap_or(usize::MAX);
        vec![
            StandardItem { label: m.status.clone(), enabled: false, ..Default::default() }.into(),
            MenuItem::Separator,
            RadioGroup {
                selected,
                select: Box::new(|t: &mut Self, i| {
                    if let Some((code, _)) = NOISE_STOPS.get(i) {
                        (t.emit)(TrayEvent::Noise(*code));
                    }
                }),
                options: NOISE_STOPS.iter().map(|(_, l)| RadioItem { label: (*l).into(), enabled: m.connected, ..Default::default() }).collect(),
            }
            .into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Game mode".into(),
                checked: m.game,
                enabled: m.connected,
                activate: Box::new(|t: &mut Self| (t.emit)(TrayEvent::Game(!t.model.game))),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem { label: "Open".into(), activate: Box::new(|t: &mut Self| (t.emit)(TrayEvent::Open)), ..Default::default() }.into(),
            StandardItem { label: "Quit".into(), activate: Box::new(|t: &mut Self| (t.emit)(TrayEvent::Quit)), ..Default::default() }.into(),
        ]
    }
}

pub struct SniTray {
    handle: Handle<Sni>,
}

impl SniTray {
    pub fn new(emit: Emit) -> Option<Self> {
        let model = TrayModel::from_state(&Default::default());
        let handle = Sni { model, emit }.spawn().ok()?;
        Some(SniTray { handle })
    }
}

impl Tray for SniTray {
    fn update(&mut self, m: &TrayModel) {
        let m = m.clone();
        self.handle.update(move |t| t.model = m);
    }
}
