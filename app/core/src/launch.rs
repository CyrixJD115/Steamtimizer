//! Per-game launch settings (the Linux side of what Lossless Scaling's Windows app does around frame generation: scaling,
//! frame caps, overlay, cursor, HDR) and the command Steamtimizer's launcher builds from them.
//!
//! Steam runs `steamtimizer-launch %command%` (one line in the game's launch options, added once). The launcher reads the
//! game's settings from `~/.config/steamtimizer/games.toml` at every start, so changing them never means editing Steam again.
//!
//! Tools used: gamescope (upscaling, resolution, cursor, VRR, HDR), DXVK/VKD3D-Proton's own limiters or MangoHud (frame cap),
//! MangoHud (overlay), GameMode, and environment variables understood by Proton and the GPU drivers.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::detect::{Display, Status};
use crate::util::{config_dir, state_dir};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    #[default]
    Fsr,
    Nis,
    Sgsr,
    Linear,
    Nearest,
    Pixel,
}

impl Filter {
    pub const ALL: [Filter; 6] = [Filter::Fsr, Filter::Nis, Filter::Sgsr, Filter::Linear, Filter::Nearest, Filter::Pixel];
    pub fn arg(self) -> &'static str {
        match self {
            Filter::Fsr => "fsr",
            Filter::Nis => "nis",
            Filter::Sgsr => "sgsr",
            Filter::Linear => "linear",
            Filter::Nearest => "nearest",
            Filter::Pixel => "pixel",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Filter::Fsr => "AMD FSR 1",
            Filter::Nis => "NVIDIA Image Scaling",
            Filter::Sgsr => "Snapdragon GSR",
            Filter::Linear => "Bilinear",
            Filter::Nearest => "Nearest (sharp pixels)",
            Filter::Pixel => "Pixel art (smooth edges)",
        }
    }
    pub fn sharpened(self) -> bool {
        matches!(self, Filter::Fsr | Filter::Nis)
    }
}

impl std::fmt::Display for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Auto,
    Integer,
    Fit,
    Fill,
    Stretch,
}

impl Fit {
    pub const ALL: [Fit; 5] = [Fit::Auto, Fit::Integer, Fit::Fit, Fit::Fill, Fit::Stretch];
    pub fn arg(self) -> &'static str {
        match self {
            Fit::Auto => "auto",
            Fit::Integer => "integer",
            Fit::Fit => "fit",
            Fit::Fill => "fill",
            Fit::Stretch => "stretch",
        }
    }
}

impl std::fmt::Display for Fit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Fit::Auto => "Auto",
            Fit::Integer => "Integer (whole-pixel steps)",
            Fit::Fit => "Fit (keep aspect)",
            Fit::Fill => "Fill (crop edges)",
            Fit::Stretch => "Stretch",
        })
    }
}

/// gamescope: the game renders at a lower resolution and gamescope upscales it to the display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scaling {
    pub enabled: bool,
    /// Render resolution as a percentage of the display (per axis). 100 = native, no upscaling.
    pub render_pct: u32,
    pub filter: Filter,
    /// 0 (softest) to 100 (sharpest). Only FSR and NIS sharpen.
    pub sharpness: u32,
    pub fit: Fit,
    pub fullscreen: bool,
    /// Keep the mouse locked in the game (fixes cameras spinning or the cursor escaping).
    pub grab_cursor: bool,
    /// Variable refresh rate (FreeSync / G-Sync), when the display supports it.
    pub adaptive_sync: bool,
}

impl Default for Scaling {
    fn default() -> Self {
        Scaling {
            enabled: false,
            render_pct: 67,
            filter: Filter::Fsr,
            sharpness: 60,
            fit: Fit::Auto,
            fullscreen: true,
            grab_cursor: false,
            adaptive_sync: false,
        }
    }
}

/// Upscaling ratios with the names FSR/DLSS made familiar.
pub const RENDER_STEPS: &[(u32, &str)] =
    &[(100, "Native"), (77, "Ultra quality"), (67, "Quality"), (59, "Balanced"), (50, "Performance"), (33, "Ultra performance")];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Cap {
    /// No limit from Steamtimizer.
    #[default]
    Off,
    /// Refresh rate ÷ frame-generation multiplier (the steadiest frame generation).
    Auto,
    /// A fixed frame rate.
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Hud {
    #[default]
    Off,
    /// MangoHud as usual (it may count only the game's own frames).
    On,
    /// MangoHud loaded below lsfg-vk, so it counts the generated frames too.
    Output,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Launch {
    pub scaling: Scaling,
    pub cap: Cap,
    pub cap_fps: u32,
    pub hud: Hud,
    /// What the MangoHud overlay shows, and where.
    pub hud_layout: crate::mangohud::Layout,
    pub hud_position: crate::mangohud::Position,
    pub gamemode: bool,
    /// Hybrid laptops: start the game on the discrete GPU.
    pub dgpu: bool,
    pub hdr: bool,
    /// Proton: NTSYNC (faster thread sync; Proton 10+ and kernel 6.14+).
    pub ntsync: bool,
    /// Proton: new WoW64 mode, which lsfg-vk recommends for 32-bit games.
    pub wow64: bool,
    /// Proton: native Wayland instead of XWayland (experimental).
    pub wayland: bool,
    pub env: BTreeMap<String, String>,
    /// Extra arguments for the game, after its command.
    pub args: String,
}

impl Launch {
    pub fn is_default(&self) -> bool {
        *self == Launch::default()
    }
}

/// Every game's launch settings: `~/.config/steamtimizer/games.toml`, keyed by App ID.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub games: BTreeMap<String, Launch>,
}

pub fn store_path() -> PathBuf {
    config_dir().join("games.toml")
}

impl Store {
    pub fn load() -> Result<Store> {
        match fs::read_to_string(store_path()) {
            Ok(t) => toml::from_str(&t).with_context(|| format!("reading {}", store_path().display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", store_path().display())),
        }
    }
    pub fn get(&self, appid: u32) -> Launch {
        self.games.get(&appid.to_string()).cloned().unwrap_or_default()
    }
    pub fn set(&mut self, appid: u32, l: Launch) {
        if l.is_default() {
            self.games.remove(&appid.to_string());
        } else {
            self.games.insert(appid.to_string(), l);
        }
    }
    pub fn save(&self) -> Result<()> {
        let p = store_path();
        fs::create_dir_all(p.parent().context("no config dir")?)?;
        let tmp = p.with_extension("toml.tmp");
        fs::write(&tmp, toml::to_string_pretty(self)?)?;
        fs::rename(&tmp, &p)?;
        Ok(())
    }
}

/// What the launcher knows when it builds a game's command.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    pub appid: u32,
    /// The lsfg-vk multiplier the game will start with (None: frame generation off).
    pub fg_multiplier: Option<u32>,
    /// A Proton game (DXVK/VKD3D limiters apply).
    pub proton: bool,
    pub display: Option<Display>,
    pub has_gamescope: bool,
    pub has_mangohud: bool,
    pub has_gamemode: bool,
    /// Environment that moves a game to the discrete GPU on this machine (empty when there's no hybrid setup).
    pub offload_env: Vec<(String, String)>,
}

impl Ctx {
    pub fn from_status(appid: u32, s: &Status, fg_multiplier: Option<u32>, proton: bool) -> Ctx {
        Ctx {
            appid,
            fg_multiplier,
            proton,
            display: s.display,
            has_gamescope: s.tools.gamescope,
            has_mangohud: s.tools.mangohud,
            has_gamemode: s.tools.gamemode,
            offload_env: offload_env(s),
        }
    }
}

/// The variables `prime-run` sets (NVIDIA), or `DRI_PRIME=1` (Mesa), for hybrid machines.
pub fn offload_env(s: &Status) -> Vec<(String, String)> {
    let Some(d) = s.discrete_gpu().filter(|_| s.hybrid()) else { return Vec::new() };
    let kv = |k: &str, v: &str| (k.to_string(), v.to_string());
    if d.is_nvidia() {
        vec![kv("__NV_PRIME_RENDER_OFFLOAD", "1"), kv("__VK_LAYER_NV_optimus", "NVIDIA_only"), kv("__GLX_VENDOR_LIBRARY_NAME", "nvidia")]
    } else {
        vec![kv("DRI_PRIME", "1")]
    }
}

pub fn log_dir() -> PathBuf {
    state_dir().join("logs")
}

/// Where lsfg-vk writes its log for a game started through the launcher (only when it loads for that game).
pub fn lsfg_log(appid: u32) -> PathBuf {
    log_dir().join(format!("{appid}.lsfg.log"))
}

/// The finished command: environment to add, and the program with its arguments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub env: Vec<(String, String)>,
    pub argv: Vec<String>,
    /// Things the user should know (a tool is missing, two options clash).
    pub notes: Vec<String>,
}

impl Plan {
    /// One line, as it would look in a terminal (for the preview).
    pub fn display(&self) -> String {
        let q = |s: &str| if s.is_empty() || s.contains([' ', '"', '\'']) { format!("'{s}'") } else { s.to_string() };
        let mut parts: Vec<String> = self.env.iter().map(|(k, v)| format!("{k}={}", q(v))).collect();
        parts.extend(self.argv.iter().map(|a| q(a)));
        parts.join(" ")
    }
}

/// The frame cap this launch applies, if any.
pub fn cap_fps(l: &Launch, c: &Ctx) -> Option<u32> {
    match l.cap {
        Cap::Off => None,
        Cap::Custom => (l.cap_fps > 0).then_some(l.cap_fps),
        Cap::Auto => {
            let hz = c.display?.refresh;
            Some(c.fg_multiplier.filter(|m| *m > 1).map_or(hz, |m| crate::detect::base_fps(hz, m)))
        }
    }
}

/// Build the command for `cmd` (what Steam passed as `%command%`).
pub fn plan(l: &Launch, c: &Ctx, cmd: &[String]) -> Plan {
    let mut p = Plan::default();
    let mut env = |k: &str, v: String| p.env.push((k.to_string(), v));
    env("LSFGVK_LOG_FILE", lsfg_log(c.appid).display().to_string());
    let fg = c.fg_multiplier.is_some_and(|m| m > 1);
    if l.dgpu {
        for (k, v) in &c.offload_env {
            env(k, v.clone());
        }
    }
    if l.ntsync {
        env("PROTON_USE_NTSYNC", "1".into());
    }
    if l.wow64 {
        env("PROTON_USE_WOW64", "1".into());
    }
    if l.wayland {
        env("PROTON_ENABLE_WAYLAND", "1".into());
    }
    if l.hdr {
        env("DXVK_HDR", "1".into());
        env("PROTON_ENABLE_HDR", "1".into());
    }
    let gamescope = l.scaling.enabled && c.has_gamescope;
    let cap = cap_fps(l, c);
    // Frame cap: DXVK and VKD3D-Proton limit inside the game, before lsfg-vk, so they always cap real frames. Native games
    // fall back to MangoHud's limiter (in its config file when the overlay is on, else MangoHud hidden), unless MangoHud is
    // loaded below lsfg-vk, where it would cap the generated frames too.
    if let Some(fps) = cap {
        env("DXVK_FRAME_RATE", fps.to_string());
        env("VKD3D_FRAME_RATE", fps.to_string());
    }
    if c.has_mangohud {
        if l.hud == Hud::Off {
            if let Some(fps) = crate::mangohud::limiter(l, c).filter(|_| !gamescope) {
                env("MANGOHUD", "1".into());
                env("MANGOHUD_CONFIG", format!("fps_limit={fps},no_display"));
            }
        } else if gamescope && l.hud == Hud::On {
            // Inside gamescope the plain overlay is mangoapp (--mangoapp below), which reads the same config file. Counting
            // generated frames still loads MangoHud in the game, below lsfg-vk, which works inside gamescope too.
            env("MANGOHUD_CONFIGFILE", crate::mangohud::config_path(c.appid).display().to_string());
        } else {
            for (k, v) in crate::mangohud::env(l, c) {
                env(&k, v);
            }
        }
    }
    if gamescope && fg && !l.hdr {
        // lsfg-vk's troubleshooting: V-Sync pacing under gamescope needs gamescope's WSI layer off.
        env("ENABLE_GAMESCOPE_WSI", "0".into());
    }
    for (k, v) in &l.env {
        if !k.is_empty() {
            env(k, v.clone());
        }
    }

    if l.gamemode {
        if c.has_gamemode {
            p.argv.push("gamemoderun".into());
        } else {
            p.notes.push("GameMode is on but gamemoderun isn't installed (pacman -S gamemode).".into());
        }
    }
    if l.scaling.enabled && !c.has_gamescope {
        p.notes.push("Scaling needs gamescope (pacman -S gamescope); the game starts without it.".into());
    }
    if gamescope {
        let s = &l.scaling;
        p.argv.push("gamescope".into());
        if let Some(d) = c.display {
            let pct = s.render_pct.clamp(25, 100);
            let (rw, rh) = ((d.width * pct / 100).max(320), (d.height * pct / 100).max(200));
            p.argv.extend(["-W", &d.width.to_string(), "-H", &d.height.to_string()].map(String::from));
            p.argv.extend(["-w", &rw.to_string(), "-h", &rh.to_string()].map(String::from));
            p.argv.extend(["-r".to_string(), d.refresh.to_string()]);
        } else {
            p.notes.push("The display resolution is unknown, so gamescope picks its own.".into());
        }
        p.argv.extend(["-F".to_string(), s.filter.arg().to_string(), "-S".to_string(), s.fit.arg().to_string()]);
        if s.filter.sharpened() {
            // gamescope: 0 is the sharpest, 20 the softest.
            p.argv.extend(["--sharpness".to_string(), (20 - s.sharpness.min(100) / 5).to_string()]);
        }
        if s.fullscreen {
            p.argv.push("-f".into());
        }
        if s.grab_cursor {
            p.argv.push("--force-grab-cursor".into());
        }
        if s.adaptive_sync {
            p.argv.push("--adaptive-sync".into());
        }
        if l.hdr {
            p.argv.push("--hdr-enabled".into());
            if fg {
                p.notes.push(
                    "HDR in gamescope needs its WSI layer, which lsfg-vk's V-Sync pacing may not like; if frames stutter, try HDR off."
                        .into(),
                );
            }
        }
        if l.hud == Hud::On && c.has_mangohud {
            p.argv.push("--mangoapp".into());
        }
        p.argv.push("--".into());
    }
    if l.hud != Hud::Off && !c.has_mangohud {
        p.notes.push("The overlay needs MangoHud (pacman -S mangohud).".into());
    }
    if cap.is_some() && !c.proton && !c.has_mangohud {
        p.notes.push("This looks like a native game: the frame cap needs MangoHud, or set it in the game.".into());
    }
    p.argv.extend(cmd.iter().cloned());
    p.argv.extend(crate::steamcfg::argv_words(&l.args));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx {
            appid: 42,
            fg_multiplier: Some(2),
            proton: true,
            display: Some(Display { width: 1920, height: 1080, refresh: 144 }),
            has_gamescope: true,
            has_mangohud: true,
            has_gamemode: true,
            offload_env: vec![("__NV_PRIME_RENDER_OFFLOAD".into(), "1".into())],
        }
    }

    fn env<'a>(p: &'a Plan, k: &str) -> Option<&'a str> {
        p.env.iter().find(|(ek, _)| ek == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn defaults_change_nothing_but_the_log() {
        let p = plan(&Launch::default(), &ctx(), &["game".into()]);
        assert_eq!(p.argv, vec!["game"]);
        assert_eq!(p.env.len(), 1);
        assert!(env(&p, "LSFGVK_LOG_FILE").unwrap().ends_with("logs/42.lsfg.log"));
    }

    #[test]
    fn auto_cap_is_refresh_over_multiplier_and_mangohud_only_for_native() {
        let l = Launch { cap: Cap::Auto, ..Default::default() };
        let p = plan(&l, &ctx(), &["game".into()]);
        assert_eq!(env(&p, "DXVK_FRAME_RATE"), Some("72"));
        assert_eq!(env(&p, "MANGOHUD"), None);
        let native = plan(&l, &Ctx { proton: false, ..ctx() }, &["game".into()]);
        assert_eq!(env(&native, "MANGOHUD_CONFIG"), Some("fps_limit=72,no_display"));
        let out = plan(&Launch { hud: Hud::Output, ..l }, &Ctx { proton: false, ..ctx() }, &["game".into()]);
        assert_eq!(env(&out, "MANGOHUD_CONFIG"), None, "a limiter below lsfg-vk would cap generated frames");
        assert_eq!(env(&out, "VK_INSTANCE_LAYERS"), Some(crate::mangohud::LAYERS));
    }

    #[test]
    fn gamescope_upscales_from_the_render_percentage() {
        let l = Launch {
            scaling: Scaling { enabled: true, render_pct: 50, sharpness: 100, grab_cursor: true, ..Default::default() },
            gamemode: true,
            hud: Hud::On,
            dgpu: true,
            args: "-dx11 -name=\"a b\"".into(),
            ..Default::default()
        };
        let p = plan(&l, &ctx(), &["proton".into(), "run".into()]);
        assert_eq!(
            p.argv.join(" "),
            "gamemoderun gamescope -W 1920 -H 1080 -w 960 -h 540 -r 144 -F fsr -S auto --sharpness 0 -f --force-grab-cursor --mangoapp -- proton run -dx11 -name=a b"
        );
        assert_eq!(p.argv.last().map(String::as_str), Some("-name=a b"));
        assert_eq!(env(&p, "ENABLE_GAMESCOPE_WSI"), Some("0"));
        assert_eq!(env(&p, "MANGOHUD"), None, "inside gamescope the overlay is --mangoapp");
        assert_eq!(env(&p, "__NV_PRIME_RENDER_OFFLOAD"), Some("1"));
        // Counting generated frames: MangoHud in the game, below lsfg-vk, not mangoapp.
        let all = plan(&Launch { hud: Hud::Output, ..l }, &ctx(), &["game".into()]);
        assert!(!all.argv.contains(&"--mangoapp".to_string()));
        assert_eq!(env(&all, "VK_INSTANCE_LAYERS"), Some(crate::mangohud::LAYERS));
    }

    #[test]
    fn missing_tools_are_skipped_with_a_note() {
        let l = Launch { scaling: Scaling { enabled: true, ..Default::default() }, gamemode: true, ..Default::default() };
        let p = plan(&l, &Ctx { has_gamescope: false, has_gamemode: false, ..ctx() }, &["game".into()]);
        assert_eq!(p.argv, vec!["game"]);
        assert_eq!(p.notes.len(), 2);
    }

    #[test]
    fn store_round_trips_and_drops_defaults() {
        let mut s = Store::default();
        s.set(1, Launch { gamemode: true, ..Default::default() });
        s.set(2, Launch::default());
        let t = toml::to_string_pretty(&s).unwrap();
        let back: Store = toml::from_str(&t).unwrap();
        assert!(back.get(1).gamemode);
        assert!(!back.games.contains_key("2"));
    }
}
