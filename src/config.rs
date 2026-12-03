//! Settings file in the per-user config dir: %APPDATA%\Unlinked, ~/Library/Application Support/Unlinked,
//! or $XDG_CONFIG_HOME/unlinked (default ~/.config/unlinked). One `key=value` per line.

use std::path::PathBuf;

use crate::photos::{COLOURS, DEFAULT_COLOUR};

fn dir() -> Option<PathBuf> {
    let env = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        env("APPDATA").map(|d| d.join("Unlinked"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library").join("Application Support").join("Unlinked"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config"))).map(|d| d.join("unlinked"))
    }
}

fn file() -> Option<PathBuf> {
    dir().map(|d| d.join("settings.txt"))
}

/// The buds colour id (3 green, 6 grey, 8 gold, 10 purple); gold when unset or invalid.
pub fn colour() -> u8 {
    let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.strip_prefix("buds_colour="))
        .filter_map(|v| v.trim().parse::<u8>().ok())
        .find(|c| COLOURS.iter().any(|(id, _)| id == c))
        .unwrap_or(DEFAULT_COLOUR)
}

pub fn set_colour(c: u8) {
    if let (Some(d), Some(f)) = (dir(), file()) {
        let _ = std::fs::create_dir_all(d);
        let _ = std::fs::write(f, format!("buds_colour={c}\n"));
    }
}
