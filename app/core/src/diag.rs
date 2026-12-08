//! Did it work? The launcher records each start (`logs/<appid>.launch.toml`) and points lsfg-vk's log at
//! `logs/<appid>.lsfg.log`. lsfg-vk opens that log only after it has picked a profile for the game, so an empty or missing log
//! after a launch means it didn't switch on.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::launch::{log_dir, lsfg_log};
use crate::util::now_secs;

/// One start of a game through the launcher.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LaunchRecord {
    pub time: u64,
    pub env: Vec<(String, String)>,
    pub argv: Vec<String>,
    #[serde(default)]
    pub notes: Vec<String>,
    /// The launcher couldn't build the command and started the game unchanged.
    #[serde(default)]
    pub error: Option<String>,
}

pub fn record_path(appid: u32) -> PathBuf {
    log_dir().join(format!("{appid}.launch.toml"))
}

/// Save a launch record and clear the previous lsfg-vk log, so the log afterwards belongs to this launch.
pub fn begin_launch(appid: u32, mut rec: LaunchRecord) -> Result<()> {
    fs::create_dir_all(log_dir())?;
    rec.time = now_secs();
    fs::write(record_path(appid), toml::to_string(&rec)?)?;
    let _ = fs::remove_file(lsfg_log(appid));
    Ok(())
}

pub fn last_launch(appid: u32) -> Option<LaunchRecord> {
    toml::from_str(&fs::read_to_string(record_path(appid)).ok()?).ok()
}

/// Every game with a launch record, newest first.
pub fn all_launches() -> Vec<(u32, LaunchRecord)> {
    let mut v: Vec<(u32, LaunchRecord)> = fs::read_dir(log_dir())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    let id: u32 = n.strip_suffix(".launch.toml")?.parse().ok()?;
                    Some((id, last_launch(id)?))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.time));
    v
}

/// What lsfg-vk said during the game's last launch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LsfgReport {
    /// lsfg-vk picked a profile and loaded.
    pub loaded: bool,
    pub version: Option<String>,
    pub profile: Option<String>,
    /// "Steam App ID", "executable", …
    pub identified_via: Option<String>,
    /// The last multiplier it applied (after live reloads); None while paused (1x).
    pub multiplier: Option<u32>,
    pub reloads: usize,
    pub problems: Vec<String>,
}

pub fn parse_log(text: &str) -> LsfgReport {
    let mut r = LsfgReport::default();
    for line in text.lines() {
        // "(lsfg-vk) [INFO]: Using profile with name 'Palworld' (identified via Steam App ID)"
        let msg = line.split_once("]: ").map_or(line, |(_, m)| m).trim();
        if let Some(v) = msg.strip_prefix("Loaded lsfg-vk layer version ") {
            r.loaded = true;
            r.version = Some(v.trim().to_string());
        } else if let Some(rest) = msg.strip_prefix("Using profile with name '") {
            r.loaded = true;
            if let Some((name, tail)) = rest.split_once('\'') {
                r.profile = Some(name.to_string());
                r.identified_via = tail.trim().strip_prefix("(identified via ").and_then(|t| t.strip_suffix(')')).map(String::from);
            }
        } else if let Some(m) = msg.strip_prefix("Multiplier: ") {
            r.multiplier = m.trim().parse().ok();
        } else if msg == "(Disabled)" {
            r.multiplier = None;
        } else if msg.starts_with("Configuration file has changed") {
            r.reloads += 1;
        }
        if line.contains("[ERROR]") || line.contains("[WARN]") {
            r.problems.push(msg.to_string());
        }
    }
    r
}

pub fn lsfg_report(appid: u32) -> Option<LsfgReport> {
    fs::read_to_string(lsfg_log(appid)).ok().map(|t| parse_log(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_lsfg_vk_logs() {
        let t = "(lsfg-vk) [INFO]: Loaded lsfg-vk layer version 2.0.0\n\
                 (lsfg-vk) [INFO]: Using profile with name 'Palworld' (identified via Steam App ID)\n\
                 (lsfg-vk) [INFO]:   Multiplier: 2\n(lsfg-vk) [INFO]:   Flow scale: 0.75\n\
                 (lsfg-vk) [INFO]: Configuration file has changed, reloading...\n(lsfg-vk) [INFO]:   Multiplier: 3\n\
                 (lsfg-vk) [WARN]: something odd\n";
        let r = parse_log(t);
        assert!(r.loaded);
        assert_eq!(r.version.as_deref(), Some("2.0.0"));
        assert_eq!(r.profile.as_deref(), Some("Palworld"));
        assert_eq!(r.identified_via.as_deref(), Some("Steam App ID"));
        assert_eq!((r.multiplier, r.reloads), (Some(3), 1));
        assert_eq!(r.problems, vec!["something odd"]);
        assert!(!parse_log("").loaded);
    }
}
