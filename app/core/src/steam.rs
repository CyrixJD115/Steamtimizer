//! Steam: find every library folder, read each installed app's manifest, and tell games from Steam's own tools.
//! Read-only: Steamtimizer never writes Steam's files.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::home;
use crate::vdf::{Vdf, parse_vdf};

/// Lossless Scaling's Steam App ID. Its folder holds the `lsfg-vk.dll` that lsfg-vk loads.
pub const LOSSLESS_SCALING: u32 = 993_090;

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub appid: u32,
    pub name: String,
    pub install_dir: PathBuf,
    /// The library folder the game is installed in (the folder that holds `steamapps/`).
    pub library: PathBuf,
    pub size_bytes: u64,
    /// Unix seconds; 0 when never played.
    pub last_played: u64,
    /// Steam has made a Proton prefix for it: it runs (or ran) as a Windows game through Proton.
    pub proton: bool,
    /// Steam's cached header art, when it has one.
    pub cover: Option<PathBuf>,
}

/// Steam installs this machine may have: native, the `~/.steam` links, and Flatpak (on Windows: Program Files).
pub fn steam_roots() -> Vec<PathBuf> {
    let h = home();
    let mut out: Vec<PathBuf> = Vec::new();
    let mut candidates = vec![
        h.join(".local/share/Steam"),
        h.join(".steam/steam"),
        h.join(".steam/root"),
        h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ];
    if cfg!(windows) {
        for var in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(p) = std::env::var_os(var) {
                candidates.push(PathBuf::from(p).join("Steam"));
            }
        }
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    }
    for p in candidates {
        if !p.join("steamapps").is_dir() {
            continue;
        }
        let canon = fs::canonicalize(&p).unwrap_or(p);
        if !out.contains(&canon) {
            out.push(canon);
        }
    }
    out
}

/// Every library folder listed in Steam's `libraryfolders.vdf`, plus the roots themselves.
pub fn libraries() -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !p.join("steamapps").is_dir() {
            return;
        }
        let canon = fs::canonicalize(&p).unwrap_or(p);
        if !libs.contains(&canon) {
            libs.push(canon);
        }
    };
    for root in steam_roots() {
        if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf"))
            && let Some(v) = parse_vdf(&text)
            && let Some(Vdf::Obj(folders)) = v.get("libraryfolders")
        {
            for (_, f) in folders {
                if let Some(p) = f.get("path").and_then(Vdf::as_str) {
                    push(PathBuf::from(p));
                }
            }
        }
        push(root);
    }
    libs
}

/// Steam's runtimes, Proton builds, redistributables and other non-games: never offered for frame generation.
pub fn is_tool(appid: u32, name: &str) -> bool {
    const IDS: &[u32] = &[
        228_980, // Steamworks Common Redistributables
        1_007,   // Steamworks SDK Redist
        250_820, // SteamVR
        431_960, // Wallpaper Engine
        LOSSLESS_SCALING,
    ];
    const PREFIXES: &[&str] = &["Proton ", "Proton-", "Steam Linux Runtime", "Steamworks ", "SteamVR"];
    IDS.contains(&appid) || name == "Proton Experimental" || PREFIXES.iter().any(|p| name.starts_with(p))
}

/// One `appmanifest_<id>.acf`, read into a [`Game`] (tools included; filter with [`is_tool`]).
pub fn read_manifest(library: &Path, acf: &Path) -> Option<Game> {
    let text = fs::read_to_string(acf).ok()?;
    let v = parse_vdf(&text)?;
    let st = v.get("AppState")?;
    let s = |k: &str| st.get(k).and_then(Vdf::as_str).unwrap_or("");
    let appid: u32 = s("appid").parse().ok()?;
    let name = s("name").trim().to_string();
    if name.is_empty() {
        return None;
    }
    let steamapps = library.join("steamapps");
    Some(Game {
        appid,
        install_dir: steamapps.join("common").join(s("installdir")),
        name,
        library: library.to_path_buf(),
        size_bytes: s("SizeOnDisk").parse().unwrap_or(0),
        last_played: s("LastPlayed").parse().unwrap_or(0),
        proton: steamapps.join("compatdata").join(appid.to_string()).is_dir(),
        cover: None,
    })
}

/// All installed games across every library, most recently played first.
pub fn scan() -> Vec<Game> {
    let roots = steam_roots();
    let mut games: Vec<Game> = Vec::new();
    for lib in libraries() {
        let Ok(rd) = fs::read_dir(lib.join("steamapps")) else {
            continue;
        };
        for e in rd.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !(fname.starts_with("appmanifest_") && fname.ends_with(".acf")) {
                continue;
            }
            let Some(mut g) = read_manifest(&lib, &e.path()) else {
                continue;
            };
            if is_tool(g.appid, &g.name) || games.iter().any(|x| x.appid == g.appid) {
                continue;
            }
            g.cover = cover(&roots, g.appid);
            games.push(g);
        }
    }
    games.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    games
}

/// Steam's cached art for a game, best fit for a wide card first. Newer Steam builds keep the files in hashed subfolders.
pub fn cover(roots: &[PathBuf], appid: u32) -> Option<PathBuf> {
    const WANT: &[&str] = &["header.jpg", "library_header.jpg", "library_capsule.jpg", "library_hero.jpg", "library_600x900.jpg"];
    for root in roots {
        let dir = root.join("appcache/librarycache").join(appid.to_string());
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Ok(sub) = fs::read_dir(&p) {
                    files.extend(sub.flatten().map(|s| s.path()));
                }
            } else {
                files.push(p);
            }
        }
        for want in WANT {
            if let Some(p) = files.iter().find(|p| p.file_name().is_some_and(|n| n == *want)) {
                return Some(p.clone());
            }
        }
    }
    None
}

/// Lossless Scaling's frame-generation DLL, if Lossless Scaling is installed in any library.
pub fn lossless_dll() -> Option<PathBuf> {
    libraries().into_iter().find_map(|lib| {
        let d = lib.join("steamapps/common/Lossless Scaling");
        ["lsfg-vk.dll", "Lossless.dll"].iter().map(|n| d.join(n)).find(|p| p.is_file())
    })
}

/// App IDs of Steam games running right now, read from each process's `SteamAppId` (Steam sets it for every game it starts).
pub fn running_appids() -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(env) = fs::read(e.path().join("environ")) else {
            continue;
        };
        for var in env.split(|b| *b == 0) {
            if let Some(v) = var.strip_prefix(b"SteamAppId=")
                && let Ok(id) = std::str::from_utf8(v).unwrap_or("").parse::<u32>()
                && id != 0
            {
                out.insert(id);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_filtered_and_games_are_kept() {
        assert!(is_tool(1_493_710, "Proton Experimental"));
        assert!(is_tool(1_628_350, "Steam Linux Runtime 3.0 (sniper)"));
        assert!(is_tool(4_628_710, "Proton 11.0"));
        assert!(is_tool(228_980, "Steamworks Common Redistributables"));
        assert!(is_tool(LOSSLESS_SCALING, "Lossless Scaling"));
        assert!(!is_tool(1_623_730, "Palworld"));
        assert!(!is_tool(1, "Protons and Neutrons: The Game"));
    }

    #[test]
    fn reads_a_manifest() {
        let dir = std::env::temp_dir().join(format!("steamtimizer-test-{}", std::process::id()));
        let apps = dir.join("steamapps");
        fs::create_dir_all(apps.join("compatdata/1623730")).unwrap();
        let acf = apps.join("appmanifest_1623730.acf");
        fs::write(
            &acf,
            "\"AppState\"\n{\n\t\"appid\"\t\t\"1623730\"\n\t\"name\"\t\t\"Palworld\"\n\t\"installdir\"\t\t\"Palworld\"\n\
             \t\"LastPlayed\"\t\t\"1700000000\"\n\t\"SizeOnDisk\"\t\t\"39904860007\"\n}\n",
        )
        .unwrap();
        let g = read_manifest(&dir, &acf).unwrap();
        assert_eq!((g.appid, g.name.as_str(), g.size_bytes, g.last_played), (1_623_730, "Palworld", 39_904_860_007, 1_700_000_000));
        assert!(g.proton);
        assert_eq!(g.install_dir, apps.join("common/Palworld"));
        fs::remove_dir_all(dir).ok();
    }
}
