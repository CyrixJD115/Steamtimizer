//! What's installed and what the machine has: the lsfg-vk layer and CLI, Lossless Scaling (and its branch), gamescope,
//! MangoHud, GameMode, the GPUs, and the display mode.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::steam::{self, LOSSLESS_SCALING};
use crate::util::home;

/// The display Steamtimizer plans around: the connected output with the highest refresh rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpu {
    pub name: String,
    pub discrete: bool,
    pub vendor: u32,
}

impl Gpu {
    pub fn is_nvidia(&self) -> bool {
        self.vendor == 0x10de
    }
}

#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub gamescope: bool,
    pub mangohud: bool,
    pub gamemode: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    /// lsfg-vk's Vulkan layer manifest was found (so Vulkan loads it into games).
    pub layer: bool,
    /// `lsfg-vk-cli` is on PATH (used to validate configs and to benchmark).
    pub cli: bool,
    /// lsfg-vk's version, from `lsfg-vk-cli healthcheck`.
    pub version: Option<String>,
    /// Lossless Scaling's frame-generation DLL in a Steam library.
    pub dll: Option<PathBuf>,
    /// The Steam beta branch Lossless Scaling is on (`lsfg-vk` is the one lsfg-vk 2.x wants).
    pub ls_branch: Option<String>,
    pub display: Option<Display>,
    pub gpus: Vec<Gpu>,
    pub tools: Tools,
}

impl Status {
    pub fn refresh(&self) -> Option<u32> {
        self.display.map(|d| d.refresh)
    }

    /// An integrated and a discrete GPU: games may start on the weaker one unless told otherwise.
    pub fn hybrid(&self) -> bool {
        self.gpus.iter().any(|g| g.discrete) && self.gpus.iter().any(|g| !g.discrete)
    }

    pub fn discrete_gpu(&self) -> Option<&Gpu> {
        self.gpus.iter().find(|g| g.discrete)
    }

    /// What's missing, in plain words, or None when everything is in place.
    pub fn problem(&self) -> Option<String> {
        match (self.layer, self.dll.is_some()) {
            (false, false) => {
                return Some(
                    "Neither lsfg-vk nor Lossless Scaling was found. Install lsfg-vk (yay -S lsfg-vk) and Lossless Scaling on Steam."
                        .into(),
                );
            }
            (false, true) => return Some("Lossless Scaling is installed, but the lsfg-vk layer isn't. Install it: yay -S lsfg-vk".into()),
            (true, false) => {
                return Some(
                    "lsfg-vk is installed, but Lossless Scaling isn't in your Steam libraries. It's a paid Steam app; install it (no need to run it)."
                        .into(),
                );
            }
            (true, true) => {}
        }
        let only_old_dll = self.dll.as_ref().is_some_and(|d| d.file_name().is_some_and(|n| n == "Lossless.dll"));
        if only_old_dll && self.version.as_deref().is_some_and(|v| v.starts_with('2')) {
            return Some(
                "lsfg-vk 2.x needs Lossless Scaling's 'lsfg-vk' beta branch: in Steam, Lossless Scaling → Properties → Betas → lsfg-vk."
                    .into(),
            );
        }
        None
    }
}

fn layer_dirs() -> Vec<PathBuf> {
    let mut v = vec![
        PathBuf::from("/usr/share/vulkan/implicit_layer.d"),
        PathBuf::from("/etc/vulkan/implicit_layer.d"),
        PathBuf::from("/usr/local/share/vulkan/implicit_layer.d"),
        home().join(".local/share/vulkan/implicit_layer.d"),
    ];
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        v.push(PathBuf::from(x).join("vulkan/implicit_layer.d"));
    }
    v
}

fn layer_present() -> bool {
    layer_dirs().iter().any(|d| {
        fs::read_dir(d).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("lsfg")))
    })
}

fn cli_version() -> Option<Option<String>> {
    let out = Command::new("lsfg-vk-cli").arg("healthcheck").output().ok()?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    // "Installed lsfg-vk-layer version: 2.0.0-dirty"
    let v = text
        .lines()
        .find(|l| l.contains("lsfg-vk-layer version"))
        .and_then(|l| l.rsplit(':').next())
        .map(|v| v.trim().trim_end_matches("-dirty").to_string());
    Some(v)
}

/// Is a program on PATH?
pub fn on_path(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// Lossless Scaling's beta branch, from its app manifest (`UserConfig.BetaKey`).
fn ls_branch() -> Option<String> {
    for lib in steam::libraries() {
        let Ok(t) = fs::read_to_string(lib.join(format!("steamapps/appmanifest_{LOSSLESS_SCALING}.acf"))) else { continue };
        let v = crate::vdf::parse_vdf(&t)?;
        let key = v
            .path(&["AppState", "UserConfig", "BetaKey"])
            .or_else(|| v.path(&["AppState", "MountedConfig", "BetaKey"]))
            .and_then(crate::vdf::Vdf::as_str)
            .unwrap_or("");
        return Some(if key.is_empty() { "default".into() } else { key.to_string() });
    }
    None
}

pub fn detect() -> Status {
    let ver = cli_version();
    Status {
        layer: layer_present(),
        cli: ver.is_some(),
        version: ver.flatten(),
        dll: steam::lossless_dll(),
        ls_branch: ls_branch(),
        display: display(),
        gpus: gpus(),
        tools: Tools { gamescope: on_path("gamescope"), mangohud: on_path("mangohud"), gamemode: on_path("gamemoderun") },
    }
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

/// `1920x1080` in a word, possibly with junk around it.
fn parse_res(w: &str) -> Option<(u32, u32)> {
    let (a, b) = w.split_once('x')?;
    let a: String = a.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect();
    let b: String = b.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn num(s: &str) -> Option<f64> {
    let n: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse().ok()
}

/// The current mode of the fastest connected display, best effort: KDE, Hyprland, then xrandr.
pub fn display() -> Option<Display> {
    let mut modes: Vec<(u32, u32, f64)> = Vec::new();
    if let Some(t) = run("kscreen-doctor", &["-o"]) {
        // "Modes:  1:1920x1080@60.00!  3:1920x1080@144.00*"  (current mode marked with *; may carry colour codes)
        for w in t.split_whitespace().filter(|w| w.contains('@') && w.contains('*')) {
            let (res, hz) = w.split_once('@').unwrap_or_default();
            if let (Some((x, y)), Some(hz)) = (parse_res(res), num(hz)) {
                modes.push((x, y, hz));
            }
        }
    }
    if modes.is_empty()
        && let Some(t) = run("hyprctl", &["monitors"])
    {
        // "	1920x1080@143.88000 at 0x0"
        for l in t.lines() {
            if let Some((res, hz)) = l.split_whitespace().next().and_then(|w| w.split_once('@'))
                && let (Some((x, y)), Some(hz)) = (parse_res(res), num(hz))
            {
                modes.push((x, y, hz));
            }
        }
    }
    if modes.is_empty()
        && let Some(t) = run("xrandr", &["--current"])
    {
        // "   1920x1080    143.88*+"
        for l in t.lines().filter(|l| l.starts_with("   ") && l.contains('*')) {
            let mut words = l.split_whitespace();
            let Some((x, y)) = words.next().and_then(parse_res) else { continue };
            if let Some(hz) = words.find(|w| w.contains('*')).and_then(num) {
                modes.push((x, y, hz));
            }
        }
    }
    modes
        .into_iter()
        .filter(|m| (24.0..=1000.0).contains(&m.2))
        .max_by(|a, b| a.2.total_cmp(&b.2).then((a.0 * a.1).cmp(&(b.0 * b.1))))
        .map(|(width, height, hz)| Display { width, height, refresh: hz.round() as u32 })
}

/// Vulkan GPUs from `vulkaninfo --summary` (empty when vulkan-tools isn't installed).
pub fn gpus() -> Vec<Gpu> {
    let Some(t) = run("vulkaninfo", &["--summary"]) else { return Vec::new() };
    let mut out: Vec<Gpu> = Vec::new();
    let mut cur: Option<Gpu> = None;
    for l in t.lines().map(str::trim) {
        let Some((k, v)) = l.split_once('=') else {
            if l.starts_with("GPU") && l.ends_with(':') {
                out.extend(cur.take());
                cur = Some(Gpu { name: String::new(), discrete: false, vendor: 0 });
            }
            continue;
        };
        let Some(g) = cur.as_mut() else { continue };
        match k.trim() {
            "deviceName" => g.name = v.trim().to_string(),
            "deviceType" => g.discrete = v.contains("DISCRETE"),
            "vendorID" => g.vendor = u32::from_str_radix(v.trim().trim_start_matches("0x"), 16).unwrap_or(0),
            _ => {}
        }
    }
    out.extend(cur);
    // Software renderers (llvmpipe) aren't useful for games or benchmarks.
    out.retain(|g| !g.name.is_empty() && !g.name.contains("llvmpipe"));
    out
}

/// The in-game fps cap that fills the display exactly at this multiplier (lsfg-vk paces with V-Sync).
pub fn base_fps(refresh: u32, multiplier: u32) -> u32 {
    refresh / multiplier.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_fps_fills_the_display() {
        assert_eq!(base_fps(144, 2), 72);
        assert_eq!(base_fps(144, 3), 48);
        assert_eq!(base_fps(60, 0), 60);
    }

    #[test]
    fn parses_resolutions_with_noise() {
        assert_eq!(parse_res("3:1920x1080"), Some((1920, 1080)));
        assert_eq!(parse_res("\u{1b}[0m2560x1440"), Some((2560, 1440)));
        assert_eq!(num("144.00*\u{1b}[0m"), Some(144.0));
    }
}
