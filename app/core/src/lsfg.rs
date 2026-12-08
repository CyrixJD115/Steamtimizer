//! lsfg-vk's `conf.toml` (version 2): read the profiles, give a game its own profile, change its settings, write it back.
//!
//! Edits go through `toml_edit`, so everything Steamtimizer doesn't change (other profiles, the `[global]` table, comments)
//! stays as the user or `lsfg-vk-ui` wrote it. Rules lsfg-vk enforces (lsfg-vk 2.0.0, `lsfg-vk-config/src/config.cpp`): only the
//! keys below are allowed, `multiplier` >= 1, `flow_scale` 0.25-1.0, and there must be at least one `[[profile]]`.
//!
//! How lsfg-vk picks a profile for a starting game, in order: `LSFGVK_PROFILE` (by name), the executable path, the Windows
//! `.exe` under Wine/Proton, the process name, then the `SteamAppId` Steam sets. The first profile whose `active_in` matches wins.
//! Steamtimizer uses the App ID, which every Steam game has and no game can mistake.

use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use crate::util::{backup_dir, now_secs, state_dir};

pub const MIN_MULT: u32 = 2;
/// Lossless Scaling's own limit; lsfg-vk sets none.
pub const MAX_MULT: u32 = 20;
pub const MIN_FLOW: f32 = 0.25;

/// The per-game knobs. Defaults are lsfg-vk's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 2 = one generated frame per real one (60 fps shows as 120).
    pub multiplier: u32,
    /// Resolution the motion is estimated at, 0.25-1.0. Lower is faster and a little blurrier.
    pub flow_scale: f32,
    /// A lighter frame-generation model: much cheaper, slightly worse.
    pub performance_mode: bool,
    /// Switch the game's present mode to FIFO (V-Sync), which lsfg-vk's pacing relies on.
    pub override_present_mode: bool,
    /// Leave the game's swapchain image count alone (for games that break when it changes).
    pub preserve_swapchain_image_count: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            multiplier: 2,
            flow_scale: 1.0,
            performance_mode: false,
            override_present_mode: true,
            preserve_swapchain_image_count: false,
        }
    }
}

pub struct Preset {
    pub name: &'static str,
    pub blurb: &'static str,
    pub settings: Settings,
}

const fn preset(multiplier: u32, flow_scale: f32, performance_mode: bool) -> Settings {
    Settings { multiplier, flow_scale, performance_mode, override_present_mode: true, preserve_swapchain_image_count: false }
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "Quality", blurb: "2x, full detail. Start here.", settings: preset(2, 1.0, false) },
    Preset { name: "Balanced", blurb: "2x, cheaper motion estimate.", settings: preset(2, 0.75, false) },
    Preset { name: "Smooth", blurb: "3x with the lighter model.", settings: preset(3, 0.75, true) },
    Preset { name: "Max FPS", blurb: "4x, lightest. More artifacts.", settings: preset(4, 0.5, true) },
];

impl Settings {
    pub fn preset_name(&self) -> Option<&'static str> {
        PRESETS.iter().find(|p| p.settings == *self).map(|p| p.name)
    }
    pub fn paused(&self) -> bool {
        self.multiplier <= 1
    }
    /// `2x · 75% · perf`
    pub fn summary(&self) -> String {
        if self.paused() {
            return "paused".into();
        }
        let mut s = format!("{}x · {:.0}%", self.multiplier, self.flow_scale * 100.0);
        if self.performance_mode {
            s.push_str(" · perf");
        }
        s
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub active_in: Vec<String>,
    pub settings: Settings,
}

/// `conf.toml` as loaded: the editable document and the profiles read from it.
#[derive(Clone, Debug)]
pub struct Config {
    pub path: PathBuf,
    doc: DocumentMut,
    pub profiles: Vec<Profile>,
    /// The file existed when loaded (otherwise this is lsfg-vk's default, written on the first save).
    pub existed: bool,
}

/// lsfg-vk's own default file (what the layer writes on first run).
const DEFAULT_CONFIG: &str = r#"version = 2

[global]
allow_fp16 = true

[[profile]]
name = "4x FG / 85% [Performance]"
active_in = ["vkcube", "vkcubepp"]
multiplier = 4
flow_scale = 0.85
performance_mode = true

[[profile]]
name = "2x FG / 100%"
active_in = ["GenshinImpact.exe"]
"#;

fn read_profile(t: &Table) -> Profile {
    let d = Settings::default();
    let b = |k: &str, def: bool| t.get(k).and_then(Item::as_bool).unwrap_or(def);
    let active_in = match t.get("active_in") {
        Some(i) if i.is_str() => vec![i.as_str().unwrap_or_default().to_string()],
        Some(i) => i.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
        None => Vec::new(),
    };
    let flow = t.get("flow_scale").and_then(|i| i.as_float().or_else(|| i.as_integer().map(|n| n as f64)));
    Profile {
        name: t.get("name").and_then(Item::as_str).unwrap_or("").to_string(),
        active_in,
        settings: Settings {
            multiplier: t.get("multiplier").and_then(Item::as_integer).map(|n| n.max(1) as u32).unwrap_or(d.multiplier),
            flow_scale: flow.map(|f| f as f32).unwrap_or(d.flow_scale),
            performance_mode: b("performance_mode", d.performance_mode),
            override_present_mode: b("override_present_mode", d.override_present_mode),
            preserve_swapchain_image_count: b("preserve_swapchain_image_count", d.preserve_swapchain_image_count),
        },
    }
}

fn write_settings(t: &mut Table, s: &Settings) {
    // 1 keeps lsfg-vk loaded but generates nothing: a pause that applies live.
    t["multiplier"] = value(s.multiplier.clamp(1, MAX_MULT) as i64);
    // Two decimals: 0.75 stays 0.75 instead of 0.75000000298 from f32.
    t["flow_scale"] = value((s.flow_scale.clamp(MIN_FLOW, 1.0) as f64 * 100.0).round() / 100.0);
    t["performance_mode"] = value(s.performance_mode);
    t["override_present_mode"] = value(s.override_present_mode);
    t["preserve_swapchain_image_count"] = value(s.preserve_swapchain_image_count);
}

fn set_active_in(t: &mut Table, ids: &[String]) {
    let mut a = Array::new();
    for id in ids {
        a.push(id.as_str());
    }
    t["active_in"] = value(a);
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let (text, existed) = match fs::read_to_string(path) {
            Ok(t) => (t, true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (DEFAULT_CONFIG.to_string(), false),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        Self::parse(path, &text, existed)
    }

    pub fn parse(path: &Path, text: &str, existed: bool) -> Result<Self> {
        let doc: DocumentMut = text.parse().with_context(|| format!("{} is not valid TOML", path.display()))?;
        match doc.get("version").and_then(Item::as_integer) {
            Some(2) => {}
            Some(v) => bail!("{} is lsfg-vk config version {v}; Steamtimizer needs version 2 (lsfg-vk 2.x)", path.display()),
            None => bail!("{} has no `version = 2`: it was not written by lsfg-vk 2.x", path.display()),
        }
        let mut c = Config { path: path.to_path_buf(), doc, profiles: Vec::new(), existed };
        c.profiles = c.tables()?.iter().map(read_profile).collect();
        Ok(c)
    }

    fn tables(&self) -> Result<&ArrayOfTables> {
        match self.doc.get("profile") {
            Some(i) => i.as_array_of_tables().context("`profile` must be written as [[profile]] tables"),
            None => bail!("the config has no [[profile]] tables"),
        }
    }

    fn tables_mut(&mut self) -> Result<&mut ArrayOfTables> {
        if self.doc.get("profile").is_none() {
            self.doc["profile"] = Item::ArrayOfTables(ArrayOfTables::new());
        }
        self.doc["profile"].as_array_of_tables_mut().context("`profile` must be written as [[profile]] tables")
    }

    fn reload_profiles(&mut self) -> Result<()> {
        self.profiles = self.tables()?.iter().map(read_profile).collect();
        Ok(())
    }

    /// Index of the profile lsfg-vk would use for this Steam game (by App ID).
    pub fn profile_for(&self, appid: u32) -> Option<usize> {
        let id = appid.to_string();
        self.profiles.iter().position(|p| p.active_in.contains(&id))
    }

    pub fn settings_for(&self, appid: u32) -> Option<Settings> {
        self.profile_for(appid).map(|i| self.profiles[i].settings)
    }

    fn unique_name(&self, base: &str, appid: u32) -> String {
        if !self.profiles.iter().any(|p| p.name == base) {
            return base.to_string();
        }
        format!("{base} ({appid})")
    }

    /// Turn frame generation on for a game, or change its settings. A game without a profile gets its own, named after it.
    /// If its profile is shared with other games, the shared profile changes (see [`Config::split`] to separate it first).
    pub fn set_game(&mut self, appid: u32, game_name: &str, s: &Settings) -> Result<()> {
        match self.profile_for(appid) {
            Some(i) => {
                let t = self.tables_mut()?.get_mut(i).context("profile vanished")?;
                write_settings(t, s);
            }
            None => {
                let name = self.unique_name(game_name, appid);
                let mut t = Table::new();
                t["name"] = value(name);
                set_active_in(&mut t, &[appid.to_string()]);
                write_settings(&mut t, s);
                self.tables_mut()?.push(t);
            }
        }
        self.reload_profiles()
    }

    /// Give a game that shares a profile its own copy of the same settings.
    pub fn split(&mut self, appid: u32, game_name: &str) -> Result<()> {
        let Some(i) = self.profile_for(appid) else {
            return Ok(());
        };
        let s = self.profiles[i].settings;
        self.remove_from(i, appid)?;
        self.set_game(appid, game_name, &s)
    }

    fn remove_from(&mut self, i: usize, appid: u32) -> Result<()> {
        let id = appid.to_string();
        let rest: Vec<String> = self.profiles[i].active_in.iter().filter(|a| **a != id).cloned().collect();
        let only_profile = self.profiles.len() == 1;
        let tables = self.tables_mut()?;
        if rest.is_empty() && !only_profile {
            tables.remove(i);
        } else {
            // lsfg-vk refuses a config without profiles: keep the last one, matching nothing.
            set_active_in(tables.get_mut(i).context("profile vanished")?, &rest);
        }
        self.reload_profiles()
    }

    /// Turn frame generation off for a game: drop it from every profile that names its App ID.
    pub fn disable_game(&mut self, appid: u32) -> Result<()> {
        while let Some(i) = self.profile_for(appid) {
            self.remove_from(i, appid)?;
        }
        Ok(())
    }

    pub fn allow_fp16(&self) -> bool {
        self.doc.get("global").and_then(|g| g.get("allow_fp16")).and_then(Item::as_bool).unwrap_or(true)
    }

    pub fn set_allow_fp16(&mut self, on: bool) {
        if self.doc.get("global").is_none() {
            self.doc["global"] = Item::Table(Table::new());
        }
        self.doc["global"]["allow_fp16"] = value(on);
    }

    pub fn log_level(&self) -> String {
        self.doc.get("global").and_then(|g| g.get("log_level")).and_then(Item::as_str).unwrap_or("info").to_string()
    }

    pub fn set_log_level(&mut self, level: &str) {
        if self.doc.get("global").is_none() {
            self.doc["global"] = Item::Table(Table::new());
        }
        self.doc["global"]["log_level"] = value(level);
    }

    /// Set or clear the `dll` override.
    pub fn set_dll_override(&mut self, dll: Option<&str>) {
        if self.doc.get("global").is_none() {
            self.doc["global"] = Item::Table(Table::new());
        }
        match dll {
            Some(d) if !d.trim().is_empty() => self.doc["global"]["dll"] = value(d.trim()),
            _ => {
                if let Some(g) = self.doc["global"].as_table_mut() {
                    g.remove("dll");
                }
            }
        }
    }

    /// The `dll` override, if set (lsfg-vk otherwise finds Lossless Scaling in the Steam libraries itself).
    pub fn dll_override(&self) -> Option<String> {
        self.doc.get("global").and_then(|g| g.get("dll")).and_then(Item::as_str).map(String::from)
    }

    pub fn render(&self) -> String {
        self.doc.to_string()
    }

    /// Validate with lsfg-vk's own parser, back up the current file (when `backup`), and replace it atomically.
    /// lsfg-vk watches the folder and reloads the new file in running games.
    pub fn save(&self, backup: bool) -> Result<SaveReport> {
        let text = self.render();
        let checked = validate(&text)?;
        let mut backed_up = None;
        if backup && self.path.is_file() {
            let dir = backup_dir();
            fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
            // Never overwrite an older backup, even when several saves land in the same second.
            let t = now_secs();
            let dst = (0..)
                .map(|n| dir.join(if n == 0 { format!("conf-{t}.toml") } else { format!("conf-{t}-{n}.toml") }))
                .find(|p| !p.exists())
                .context("no free backup name")?;
            fs::copy(&self.path, &dst).with_context(|| format!("backing up to {}", dst.display()))?;
            backed_up = Some(dst);
        }
        let parent = self.path.parent().context("config path has no folder")?;
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        let tmp = parent.join(".conf.toml.steamtimizer-tmp");
        fs::write(&tmp, &text).with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, &self.path).with_context(|| format!("replacing {}", self.path.display()))?;
        Ok(SaveReport { backed_up, checked })
    }
}

#[derive(Debug)]
pub struct SaveReport {
    pub backed_up: Option<PathBuf>,
    /// `lsfg-vk-cli validate` accepted the file (false: the CLI isn't installed, so it wasn't checked).
    pub checked: bool,
}

/// Run `lsfg-vk-cli validate` on the text. Ok(false) when the CLI isn't available.
pub fn validate(text: &str) -> Result<bool> {
    let dir = state_dir();
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let probe = dir.join("validate.toml");
    fs::write(&probe, text)?;
    let out = match Command::new("lsfg-vk-cli").arg("validate").arg("-c").arg(&probe).output() {
        Ok(o) => o,
        Err(_) => return Ok(false),
    };
    if out.status.success() {
        return Ok(true);
    }
    let msg = String::from_utf8_lossy(&out.stderr);
    let msg: Vec<&str> = msg.lines().filter(|l| !l.starts_with("Validating configuration file")).collect();
    bail!("lsfg-vk rejected the new config, nothing was written: {}", msg.join(" ").trim())
}

/// Backups Steamtimizer made, newest first.
pub fn backups() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(backup_dir())
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = r#"version = 2

[global]
allow_fp16 = true
log_level = "info"

# my genshin profile
[[profile]]
active_in = "GenshinImpact.exe"
flow_scale = 1.0
multiplier = 2
name = "2x FG / 100%"
"#;

    fn cfg() -> Config {
        Config::parse(Path::new("/x/conf.toml"), USER, true).unwrap()
    }

    #[test]
    fn reads_string_or_array_active_in_and_defaults() {
        let c = cfg();
        assert_eq!(c.profiles.len(), 1);
        assert_eq!(c.profiles[0].active_in, vec!["GenshinImpact.exe"]);
        assert_eq!(c.profiles[0].settings, Settings::default());
        let d = Config::parse(Path::new("/x"), DEFAULT_CONFIG, false).unwrap();
        assert_eq!(d.profiles[0].active_in, vec!["vkcube", "vkcubepp"]);
        assert_eq!(d.profiles[0].settings.summary(), "4x · 85% · perf");
    }

    #[test]
    fn enable_change_disable_keeps_the_rest_of_the_file() {
        let mut c = cfg();
        c.set_game(1_623_730, "Palworld", &PRESETS[2].settings).unwrap();
        assert_eq!(c.profile_for(1_623_730), Some(1));
        assert_eq!(c.profiles[1].name, "Palworld");
        assert_eq!(c.settings_for(1_623_730).unwrap().preset_name(), Some("Smooth"));
        let text = c.render();
        assert!(text.contains("# my genshin profile"), "{text}");
        assert!(text.contains("active_in = [\"1623730\"]"), "{text}");
        assert!(text.contains("flow_scale = 0.75"), "{text}");

        let mut s = PRESETS[0].settings;
        s.flow_scale = 0.4;
        c.set_game(1_623_730, "Palworld", &s).unwrap();
        assert_eq!(c.profiles.len(), 2);
        assert!(c.render().contains("flow_scale = 0.4\n"), "{}", c.render());

        c.disable_game(1_623_730).unwrap();
        assert_eq!(c.profile_for(1_623_730), None);
        assert_eq!(c.profiles.len(), 1);
        assert!(c.render().contains("log_level = \"info\""));
    }

    #[test]
    fn names_stay_unique_and_shared_profiles_split() {
        let mut c = cfg();
        c.set_game(1, "2x FG / 100%", &Settings::default()).unwrap();
        assert_eq!(c.profiles[1].name, "2x FG / 100% (1)");
        // Share profile 0 with game 2, then split it off.
        let t = c.tables_mut().unwrap().get_mut(0).unwrap();
        set_active_in(t, &["GenshinImpact.exe".into(), "2".into()]);
        c.reload_profiles().unwrap();
        assert_eq!(c.profile_for(2), Some(0));
        c.split(2, "Two").unwrap();
        assert_eq!(c.profiles[0].active_in, vec!["GenshinImpact.exe"]);
        assert_eq!(c.profiles[c.profile_for(2).unwrap()].name, "Two");
    }

    #[test]
    fn the_last_profile_is_kept_matching_nothing() {
        let mut c =
            Config::parse(Path::new("/x"), "version = 2\n[global]\n[[profile]]\nname = \"a\"\nactive_in = [\"5\"]\n", true).unwrap();
        c.disable_game(5).unwrap();
        assert_eq!(c.profiles.len(), 1);
        assert!(c.profiles[0].active_in.is_empty());
    }

    #[test]
    fn refuses_other_versions() {
        assert!(Config::parse(Path::new("/x"), "version = 1\n", true).is_err());
        assert!(Config::parse(Path::new("/x"), "[global]\n", true).is_err());
    }
}
