#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Unlinked: tray icon and control window for realme Buds Air7.

slint::include_modules!();

mod app;
mod bt;
mod config;
mod fonts;
#[cfg(windows)]
mod locator;
mod photos;
mod preview;
mod proto;
mod raster;
mod single;
mod tray;
mod view;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    if let Some(i) = args.iter().position(|a| a == "--preview") {
        let dir = args.get(i + 1).cloned().unwrap_or_else(|| "preview".into());
        let scale = args.iter().position(|a| a == "--scale").and_then(|j| args.get(j + 1)).and_then(|v| v.parse().ok()).unwrap_or(1.0);
        if let Err(e) = preview::run(std::path::Path::new(&dir), scale, flag("--no-assets")) {
            eprintln!("preview failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if !single::claim(|| app::post(|a| a.open())) {
        return;
    }
    if slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select().is_err() {
        std::process::exit(1);
    }
    app::init(flag("--hidden"));
    let _ = slint::run_event_loop_until_quit();
    // the Bluetooth threads block in the OS; leave without joining them
    std::process::exit(0);
}
