//! Paths and small helpers.

use std::env;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn home() -> PathBuf {
    env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// An XDG folder on Linux. On Windows: %APPDATA% for config, %LOCALAPPDATA% for the rest.
fn xdg(var: &str, fallback: &str) -> PathBuf {
    match env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ if cfg!(windows) => {
            let win = if var == "XDG_CONFIG_HOME" { "APPDATA" } else { "LOCALAPPDATA" };
            env::var_os(win).map(PathBuf::from).unwrap_or_else(|| home().join(fallback))
        }
        _ => home().join(fallback),
    }
}

/// Open a file, folder or web page with the desktop's default program.
pub fn open(target: &std::ffi::OsStr) {
    let prog = if cfg!(windows) { "explorer" } else { "xdg-open" };
    let _ = std::process::Command::new(prog).arg(target).spawn();
}

/// lsfg-vk's config file, found the way lsfg-vk finds it: `LSFGVK_CONFIG`, then `$XDG_CONFIG_HOME/lsfg-vk/conf.toml`,
/// then `~/.config/lsfg-vk/conf.toml`.
pub fn lsfg_config_path() -> PathBuf {
    match env::var_os("LSFGVK_CONFIG") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => xdg("XDG_CONFIG_HOME", ".config").join("lsfg-vk/conf.toml"),
    }
}

/// Steamtimizer's settings: `$XDG_CONFIG_HOME/steamtimizer` or `~/.config/steamtimizer`.
pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("steamtimizer")
}

/// Steamtimizer's launcher lives here: `$XDG_DATA_HOME/steamtimizer` or `~/.local/share/steamtimizer`.
pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("steamtimizer")
}

/// Steamtimizer's own folder for backups: `$XDG_STATE_HOME/steamtimizer` or `~/.local/state/steamtimizer`.
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("steamtimizer")
}

pub fn backup_dir() -> PathBuf {
    state_dir().join("backups")
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `1.2 GB`, `640 MB`.
pub fn human_size(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", bytes as f64 / 1e6) }
}

/// `today`, `3 days ago`, `never`.
pub fn ago(unix: u64) -> String {
    if unix == 0 {
        return "never played".into();
    }
    let d = now_secs().saturating_sub(unix) / 86_400;
    match d {
        0 => "played today".into(),
        1 => "played yesterday".into(),
        2..=59 => format!("played {d} days ago"),
        60..=729 => format!("played {} months ago", d / 30),
        _ => format!("played {} years ago", d / 365),
    }
}

/// `5 min`, `3 h`, `2 days` since a unix time.
pub fn ago_short(unix: u64) -> String {
    let s = now_secs().saturating_sub(unix);
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => format!("{} min", s / 60),
        3600..=86_399 => format!("{} h", s / 3600),
        _ => format!("{} days", s / 86_400),
    }
}
