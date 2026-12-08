//! MangoHud: a per-game config file written by Steamtimizer (the user's own `MangoHud.conf` is never touched), the layer setup
//! that lets the overlay count lsfg-vk's generated frames, and a Steam launch line for players who don't use the launcher.
//!
//! Layer order: with `MANGOHUD=1`, MangoHud and lsfg-vk are both implicit Vulkan layers and the loader put MangoHud *above*
//! lsfg-vk (checked with `VK_LOADER_DEBUG=layer`: lsfg-vk is inserted next to the driver, MangoHud on top), so the overlay
//! counts only the game's own frames. Enabling MangoHud by name in `VK_INSTANCE_LAYERS` instead makes it an explicit layer,
//! which the loader places *below* the implicit ones, between lsfg-vk and the driver: it then sees every presented frame,
//! generated ones included. The approach from MangoHud issue #1732, also used by Arktimizer.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::launch::{Ctx, Hud, Launch, cap_fps};
use crate::steamcfg::LaunchLine;
use crate::util::config_dir;

/// MangoHud's layer names (64- and 32-bit). The loader skips the one that doesn't match the game.
pub const LAYERS: &str = "VK_LAYER_MANGOHUD_overlay_x86_64:VK_LAYER_MANGOHUD_overlay_x86";
/// MangoHud's default key to show or hide the overlay.
pub const TOGGLE_KEY: &str = "Shift_R+F12";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Frame rate and frame time on one line.
    Minimal,
    /// Frame rate, frame-time graph, GPU and CPU load.
    #[default]
    Standard,
    /// Everything: temperatures, power, clocks, memory, GPU and driver names.
    Full,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::Minimal, Layout::Standard, Layout::Full];
    pub fn label(self) -> &'static str {
        match self {
            Layout::Minimal => "Minimal",
            Layout::Standard => "Standard",
            Layout::Full => "Full",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Position {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Position {
    pub const ALL: [Position; 4] = [Position::TopLeft, Position::TopRight, Position::BottomLeft, Position::BottomRight];
    pub fn arg(self) -> &'static str {
        match self {
            Position::TopLeft => "top-left",
            Position::TopRight => "top-right",
            Position::BottomLeft => "bottom-left",
            Position::BottomRight => "bottom-right",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Position::TopLeft => "Top left",
            Position::TopRight => "Top right",
            Position::BottomLeft => "Bottom left",
            Position::BottomRight => "Bottom right",
        }
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// The game's MangoHud config file.
pub fn config_path(appid: u32) -> PathBuf {
    config_dir().join("mangohud").join(format!("{appid}.conf"))
}

/// MangoHud's frame limiter, when this launch should use it: native games only (Proton games are capped by DXVK/VKD3D,
/// inside the game), and never while MangoHud sits below lsfg-vk, where it would cap the generated frames too.
pub fn limiter(l: &Launch, c: &Ctx) -> Option<u32> {
    cap_fps(l, c).filter(|_| !c.proton && l.hud != Hud::Output)
}

pub fn config_text(l: &Launch, c: &Ctx) -> String {
    let mut o: Vec<String> = vec![
        "# Written by Steamtimizer for this game. Change it in Steamtimizer: it is rewritten at every launch.".into(),
        format!("position={}", l.hud_position.arg()),
        "background_alpha=0.4".into(),
        "round_corners=8".into(),
        "font_size=20".into(),
        format!("toggle_hud={TOGGLE_KEY}"),
    ];
    let fg = c.fg_multiplier.filter(|m| *m > 1);
    if l.hud == Hud::Output && fg.is_some() {
        // The frame rate shown is lsfg-vk's output, so say so.
        o.push("fps_text=FG".into());
    }
    match l.hud_layout {
        Layout::Minimal => o.extend(["horizontal", "hud_compact", "fps", "frametime"].map(String::from)),
        Layout::Standard => o.extend(["fps", "frametime", "frame_timing", "gpu_stats", "cpu_stats", "vram", "ram"].map(String::from)),
        Layout::Full => o.extend(
            [
                "fps",
                "frametime",
                "frame_timing",
                "gpu_name",
                "gpu_stats",
                "gpu_temp",
                "gpu_power",
                "gpu_core_clock",
                "gpu_mem_clock",
                "cpu_stats",
                "cpu_temp",
                "cpu_power",
                "core_load",
                "vram",
                "ram",
                "vulkan_driver",
                "wine",
                "resolution",
                "gamemode",
            ]
            .map(String::from),
        ),
    }
    // Colour the frame rate against what it should reach: the refresh rate when it counts generated frames, else the real
    // frame rate frame generation wants (refresh ÷ multiplier). Red below 75 % of that, yellow below 95 %, green above.
    if let Some(d) = c.display {
        let target = match fg {
            Some(m) if l.hud != Hud::Output => crate::detect::base_fps(d.refresh, m),
            _ => d.refresh,
        };
        o.push("fps_color_change".into());
        o.push(format!("fps_value={},{}", (target * 3 / 4).max(1), (target * 95 / 100).max(2)));
    }
    match limiter(l, c) {
        Some(fps) => o.push(format!("fps_limit={fps}")),
        None => o.push("fps_limit=0".into()),
    }
    o.join("\n") + "\n"
}

/// Write the game's MangoHud config. Returns its path.
pub fn write_config(l: &Launch, c: &Ctx) -> Result<PathBuf> {
    let p = config_path(c.appid);
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    fs::write(&p, config_text(l, c)).with_context(|| format!("writing {}", p.display()))?;
    Ok(p)
}

/// The variables that start MangoHud for this launch (empty when the overlay is off).
pub fn env(l: &Launch, c: &Ctx) -> Vec<(String, String)> {
    let file = ("MANGOHUD_CONFIGFILE".to_string(), config_path(c.appid).display().to_string());
    match l.hud {
        Hud::Off => Vec::new(),
        Hud::On => vec![("MANGOHUD".into(), "1".into()), file],
        Hud::Output => vec![("VK_INSTANCE_LAYERS".into(), LAYERS.into()), file],
    }
}

fn is_mangohud_wrapper(w: &str) -> bool {
    let w = w.trim_matches(['"', '\'']);
    w == "mangohud" || w.ends_with("/mangohud")
}

/// The game's Steam launch options with MangoHud set up as chosen, for players who don't use the launcher: the current
/// options with any earlier MangoHud setup taken out (the `mangohud` wrapper, `MANGOHUD*`, MangoHud in `VK_INSTANCE_LAYERS`),
/// then the overlay variables and, for Proton games, the frame cap. Everything else in the line is kept.
pub fn steam_line(l: &Launch, c: &Ctx, current: &str) -> String {
    let mut line = LaunchLine::parse(current);
    line.wrappers.retain(|w| !is_mangohud_wrapper(w));
    line.env.retain(|(k, v)| !k.starts_with("MANGOHUD") && !(k == "VK_INSTANCE_LAYERS" && v.contains("MANGOHUD")));
    let mut add: Vec<(String, String)> = env(l, c);
    if let Some(fps) = cap_fps(l, c).filter(|_| c.proton) {
        line.env.retain(|(k, _)| k != "DXVK_FRAME_RATE" && k != "VKD3D_FRAME_RATE");
        add.push(("DXVK_FRAME_RATE".into(), fps.to_string()));
        add.push(("VKD3D_FRAME_RATE".into(), fps.to_string()));
    }
    line.env.extend(add);
    let s = line.render();
    if s.is_empty() { "%command%".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Display;
    use crate::launch::Cap;

    fn ctx(proton: bool) -> Ctx {
        Ctx {
            appid: 1623730,
            fg_multiplier: Some(2),
            proton,
            display: Some(Display { width: 1920, height: 1080, refresh: 144 }),
            has_mangohud: true,
            ..Default::default()
        }
    }

    #[test]
    fn counting_generated_frames_uses_the_explicit_layer_and_no_limiter() {
        let l = Launch { hud: Hud::Output, cap: Cap::Auto, ..Default::default() };
        let e = env(&l, &ctx(false));
        assert!(e.iter().any(|(k, v)| k == "VK_INSTANCE_LAYERS" && v == LAYERS));
        assert!(!e.iter().any(|(k, _)| k == "MANGOHUD"), "MANGOHUD=1 would also load it above lsfg-vk");
        let t = config_text(&l, &ctx(false));
        assert!(t.contains("fps_limit=0\n") && t.contains("fps_text=FG\n") && t.contains("fps_value=108,136\n"));
        // MangoHud above lsfg-vk on a native game: its limiter caps the real frames, which is what we want.
        let on = config_text(&Launch { hud: Hud::On, ..l }, &ctx(false));
        assert!(on.contains("fps_limit=72\n") && on.contains("fps_value=54,68\n") && !on.contains("fps_text"), "{on}");
    }

    #[test]
    fn steam_line_replaces_an_old_mangohud_setup_and_keeps_the_rest() {
        let l = Launch { hud: Hud::Output, cap: Cap::Auto, ..Default::default() };
        let old = "MANGOHUD_CONFIG=fps_limit=72,no_display PROTON_LOG=1 mangohud gamemoderun %command% -dx11";
        let s = steam_line(&l, &ctx(true), old);
        assert!(!s.contains("MANGOHUD_CONFIG=") && !s.contains(" mangohud "), "{s}");
        assert!(
            s.starts_with(
                "PROTON_LOG=1 VK_INSTANCE_LAYERS=VK_LAYER_MANGOHUD_overlay_x86_64:VK_LAYER_MANGOHUD_overlay_x86 MANGOHUD_CONFIGFILE="
            ),
            "{s}"
        );
        assert!(s.ends_with("DXVK_FRAME_RATE=72 VKD3D_FRAME_RATE=72 gamemoderun %command% -dx11"), "{s}");
        // The launcher, if present, stays where it is.
        let with = format!("{} %command%", crate::steamcfg::launcher_path().display());
        assert!(steam_line(&l, &ctx(true), &with).contains("steamtimizer-launch %command%"));
        assert_eq!(steam_line(&Launch::default(), &ctx(true), ""), "%command%");
    }
}
