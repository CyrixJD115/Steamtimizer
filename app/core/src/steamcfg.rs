//! Steam's per-game launch options and Steamtimizer's launcher.
//!
//! Launch options live in `userdata/<account>/config/localconfig.vdf`. Steam keeps that file in memory and rewrites it while
//! it runs, so Steamtimizer only edits it when Steam is closed, changes nothing but the one `LaunchOptions` value, and backs
//! the file up first. When Steam is open the user copies the line instead.
//!
//! The launcher is a tiny shell script (`~/.local/share/steamtimizer/steamtimizer-launch`) that runs `steamtimizer run`, or the
//! game unchanged if Steamtimizer has been removed, so a launch option it left behind can never stop a game from starting.

use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

use crate::steam::steam_roots;
use crate::util::{backup_dir, data_dir, now_secs};

/// The launcher script Steam's launch options name.
pub fn launcher_path() -> PathBuf {
    data_dir().join("steamtimizer-launch")
}

/// Is this launch-options word Steamtimizer's launcher?
pub fn is_launcher(word: &str) -> bool {
    let w = word.trim_matches(['"', '\'']);
    w.ends_with("/steamtimizer-launch") || w.ends_with("\\steamtimizer-launch")
}

/// This program as the launcher should call it: the AppImage file itself when running from one (the path of the binary
/// inside changes with every start), else the binary.
pub fn self_exe() -> Result<PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(p) if !p.is_empty() && Path::new(&p).is_file() => Ok(PathBuf::from(p)),
        _ => Ok(std::env::current_exe()?),
    }
}

/// (Re)write the launcher so it points at `exe` (this binary). Cheap; done whenever the window opens.
pub fn write_launcher(exe: &Path) -> Result<PathBuf> {
    let p = launcher_path();
    fs::create_dir_all(p.parent().context("no data dir")?)?;
    let exe = exe.display().to_string();
    anyhow::ensure!(!exe.contains('\''), "the Steamtimizer path contains a quote");
    let script = format!(
        "#!/bin/sh\n\
         # Steamtimizer launcher. Steam runs: steamtimizer-launch <game command>.\n\
         # It applies the game's Steamtimizer launch settings, then starts the game. If Steamtimizer is gone, the game\n\
         # starts unchanged. Remove it from the game's launch options to stop using it.\n\
         ST='{exe}'\n\
         if [ -x \"$ST\" ]; then exec \"$ST\" run -- \"$@\"; fi\n\
         exec \"$@\"\n"
    );
    if fs::read_to_string(&p).ok().as_deref() != Some(script.as_str()) {
        fs::write(&p, script)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755))?;
    }
    Ok(p)
}

/// A launch-options line: `ENV=1 wrapper %command% -arg` (from Arktimizer).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchLine {
    pub env: Vec<(String, String)>,
    pub wrappers: Vec<String>,
    pub args: Vec<String>,
}

impl LaunchLine {
    /// Best-effort split. Text without `%command%` is treated as game arguments.
    pub fn parse(line: &str) -> Self {
        let words = shell_words(line);
        let mut l = LaunchLine::default();
        let (pre, post) = match words.iter().position(|w| w == "%command%") {
            Some(p) => (&words[..p], &words[p + 1..]),
            None => (&words[..0], &words[..]),
        };
        for w in pre {
            match w.split_once('=') {
                Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                    l.env.push((k.to_string(), v.to_string()))
                }
                _ => l.wrappers.push(w.clone()),
            }
        }
        l.args = post.to_vec();
        l
    }

    pub fn has_launcher(&self) -> bool {
        self.wrappers.iter().any(|w| is_launcher(w))
    }

    /// Put Steamtimizer's launcher last before `%command%` (closest to the game), or take it out.
    pub fn set_launcher(&mut self, on: bool) {
        self.wrappers.retain(|w| !is_launcher(w));
        if on {
            self.wrappers.push(quote(&launcher_path().display().to_string()));
        }
    }

    pub fn render(&self) -> String {
        let mut parts: Vec<String> = self.env.iter().map(|(k, v)| format!("{k}={}", quote(v))).collect();
        parts.extend(self.wrappers.iter().cloned());
        let rest = !self.env.is_empty() || !self.wrappers.is_empty() || !self.args.is_empty();
        if !rest {
            return String::new();
        }
        parts.push("%command%".into());
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}

fn quote(v: &str) -> String {
    if v.is_empty() || v.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
        format!("\"{}\"", v.replace('"', "\\\""))
    } else {
        v.to_string()
    }
}

/// Split a launch-options line on whitespace, keeping quoted parts together. Quotes stay as typed, except around the value
/// of a `KEY="a b"` assignment.
pub fn shell_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match (quote, c) {
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                cur.push(c);
            }
            (Some(q), c) if c == q => {
                quote = None;
                cur.push(c);
            }
            (_, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    let unq = |v: &str| {
        let b = v.as_bytes();
        if v.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[v.len() - 1] == b[0] {
            v[1..v.len() - 1].to_string()
        } else {
            v.to_string()
        }
    };
    // Only `KEY="a b"` assignments lose their quotes (render re-quotes them); every other word stays exactly as typed.
    out.into_iter()
        .map(|w| match w.split_once('=') {
            Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => format!("{k}={}", unq(v)),
            _ => w,
        })
        .collect()
}

/// Split like a POSIX shell would for `exec`: quotes group words and are removed (`-name="a b"` → `-name=a b`).
pub fn argv_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, c) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (Some(q), c) if c == q => quote = None,
            (Some('"') | None, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
                started = true;
            }
            (_, c) => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

/// Is the Steam client running? (Its launch options can't be edited safely while it is.)
pub fn steam_running() -> bool {
    if cfg!(windows) {
        // tasklist prints the image name only when a process matches the filter.
        return std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq steam.exe", "/NH"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("steam.exe"));
    }
    fs::read_dir("/proc").is_ok_and(|rd| {
        rd.flatten().any(|e| fs::read_to_string(e.path().join("comm")).is_ok_and(|c| matches!(c.trim(), "steam" | "steamwebhelper")))
    })
}

/// Every account's `localconfig.vdf`.
pub fn localconfigs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for root in steam_roots() {
        let Ok(rd) = fs::read_dir(root.join("userdata")) else { continue };
        for e in rd.flatten() {
            let p = e.path().join("config/localconfig.vdf");
            if p.is_file() && !v.contains(&p) {
                v.push(p);
            }
        }
    }
    v
}

// ---- A position-aware VDF scan, so one value can be replaced without rewriting the file. ----

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String, usize, usize),
    Open(usize),
    Close(usize),
}

fn tokens(s: &str) -> Vec<Tok> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        match b[i] {
            c if c.is_ascii_whitespace() => i += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                out.push(Tok::Open(i));
                i += 1;
            }
            b'}' => {
                out.push(Tok::Close(i));
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut v = Vec::new();
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' && i + 1 < b.len() {
                        i += 1;
                        v.push(match b[i] {
                            b'n' => b'\n',
                            b't' => b'\t',
                            c => c,
                        });
                    } else {
                        v.push(b[i]);
                    }
                    i += 1;
                }
                i += 1;
                out.push(Tok::Str(String::from_utf8_lossy(&v).into_owned(), start, i.min(b.len())));
            }
            _ => {
                let start = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'{' | b'}' | b'"') {
                    i += 1;
                }
                out.push(Tok::Str(s[start..i].to_string(), start, i));
            }
        }
    }
    out
}

/// Where a game's entry sits: the closing brace of its block, and the `LaunchOptions` value's span if present.
struct AppSpan {
    close: usize,
    value: Option<(usize, usize, String)>,
}

fn find_app(text: &str, appid: u32) -> Option<AppSpan> {
    const PATH: [&str; 5] = ["userlocalconfigstore", "software", "valve", "steam", "apps"];
    let toks = tokens(text);
    let id = appid.to_string();
    let mut stack: Vec<String> = Vec::new();
    let mut i = 0;
    let mut in_app: Option<usize> = None; // depth of the app block
    let mut value = None;
    while i < toks.len() {
        match &toks[i] {
            Tok::Str(k, _, _) => match toks.get(i + 1) {
                Some(Tok::Open(_)) => {
                    stack.push(k.to_ascii_lowercase());
                    if in_app.is_none() && stack.len() == 6 && stack[..5].iter().zip(PATH).all(|(a, b)| a == b) && stack[5] == id {
                        in_app = Some(stack.len());
                    }
                    i += 2;
                }
                Some(Tok::Str(v, vs, ve)) => {
                    if in_app == Some(stack.len()) && k.eq_ignore_ascii_case("LaunchOptions") {
                        value = Some((*vs, *ve, v.clone()));
                    }
                    i += 2;
                }
                _ => return None,
            },
            Tok::Close(pos) => {
                if in_app == Some(stack.len()) {
                    return Some(AppSpan { close: *pos, value });
                }
                stack.pop();
                i += 1;
            }
            Tok::Open(_) => return None,
        }
    }
    None
}

/// Every game's launch options in one `localconfig.vdf` text, in a single pass: App ID → options.
pub fn all_options(text: &str) -> std::collections::BTreeMap<u32, String> {
    const PATH: [&str; 5] = ["userlocalconfigstore", "software", "valve", "steam", "apps"];
    let toks = tokens(text);
    let mut out = std::collections::BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        match (&toks[i], toks.get(i + 1)) {
            (Tok::Str(k, _, _), Some(Tok::Open(_))) => {
                stack.push(k.to_ascii_lowercase());
                i += 2;
            }
            (Tok::Str(k, _, _), Some(Tok::Str(v, _, _))) => {
                if stack.len() == 6
                    && k.eq_ignore_ascii_case("LaunchOptions")
                    && stack[..5].iter().zip(PATH).all(|(a, b)| a == b)
                    && let Ok(id) = stack[5].parse::<u32>()
                {
                    out.insert(id, v.clone());
                }
                i += 2;
            }
            (Tok::Close(_), _) => {
                stack.pop();
                i += 1;
            }
            _ => return out,
        }
    }
    out
}

/// App IDs whose launch options (in any account) include Steamtimizer's launcher.
pub fn games_with_launcher() -> std::collections::BTreeSet<u32> {
    localconfigs()
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .flat_map(|t| all_options(&t))
        .filter(|(_, o)| LaunchLine::parse(o).has_launcher())
        .map(|(id, _)| id)
        .collect()
}

fn vdf_escape(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The game's launch options in one `localconfig.vdf` text (None: the game has no entry for that account).
pub fn read_options(text: &str, appid: u32) -> Option<String> {
    find_app(text, appid).map(|a| a.value.map(|v| v.2).unwrap_or_default())
}

/// Replace (or add) the game's `LaunchOptions` in the text. None when the account has no entry for the game.
pub fn write_options(text: &str, appid: u32, options: &str) -> Option<String> {
    let a = find_app(text, appid)?;
    if a.value.is_none() && options.is_empty() {
        return Some(text.to_string());
    }
    let mut out = String::with_capacity(text.len() + options.len() + 32);
    match a.value {
        Some((s, e, _)) => {
            out.push_str(&text[..s]);
            out.push_str(&vdf_escape(options));
            out.push_str(&text[e..]);
        }
        None => {
            // Indent like the closing brace's line, one level deeper.
            let line_start = text[..a.close].rfind('\n').map_or(0, |p| p + 1);
            let indent: String = text[line_start..a.close].chars().take_while(|c| *c == '\t' || *c == ' ').collect();
            out.push_str(&text[..line_start]);
            out.push_str(&format!("{indent}\t\"LaunchOptions\"\t\t{}\n", vdf_escape(options)));
            out.push_str(&text[line_start..]);
        }
    }
    Some(out)
}

/// The game's launch options for each account that has an entry for it: `(localconfig path, options)`.
pub fn launch_options(appid: u32) -> Vec<(PathBuf, String)> {
    localconfigs().into_iter().filter_map(|p| Some((p.clone(), read_options(&fs::read_to_string(&p).ok()?, appid)?))).collect()
}

/// Add or remove Steamtimizer's launcher in a game's launch options, for every account that has the game. Steam must be
/// closed. Each changed file is backed up first. Returns how many accounts changed.
pub fn set_launcher(appid: u32, on: bool) -> Result<usize> {
    if !cfg!(target_os = "linux") {
        anyhow::bail!("the launcher is a Linux shell script; on this system the launch settings don't apply");
    }
    if steam_running() {
        bail!("Steam is running; it would overwrite the change. Close Steam first, or copy the line into the game's launch options.");
    }
    let mut changed = 0;
    let files = localconfigs();
    for p in &files {
        let text = fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        let Some(cur) = read_options(&text, appid) else { continue };
        let mut line = LaunchLine::parse(&cur);
        if line.has_launcher() == on {
            continue;
        }
        line.set_launcher(on);
        let new_text = write_options(&text, appid, &line.render()).context("couldn't place the launch option")?;
        // Sanity check: the edit must read back as what was written, and nothing else may move.
        anyhow::ensure!(read_options(&new_text, appid).as_deref() == Some(line.render().as_str()), "the edit didn't read back");
        let dir = backup_dir();
        fs::create_dir_all(&dir)?;
        let account =
            p.parent().and_then(Path::parent).and_then(Path::file_name).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        fs::copy(p, dir.join(format!("localconfig-{account}-{}.vdf", now_secs())))?;
        let tmp = p.with_extension("vdf.steamtimizer-tmp");
        fs::write(&tmp, new_text)?;
        fs::rename(&tmp, p)?;
        changed += 1;
    }
    if changed == 0 && on && !files.iter().any(|p| fs::read_to_string(p).ok().and_then(|t| read_options(&t, appid)).is_some()) {
        bail!("Steam has no settings entry for this game yet. Start it once from Steam, or copy the line into its launch options.");
    }
    Ok(changed)
}

/// The line to paste into Steam when it can't be written for the user: existing options plus the launcher.
pub fn line_with_launcher(current: &str) -> String {
    let mut l = LaunchLine::parse(current);
    l.set_launcher(true);
    l.render()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\
\t\t\t\t\t\"10\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"\n\t\t\t\t\t}\n\
\t\t\t\t\t\"20\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"gamemoderun %command% -x \\\"y\\\"\"\n\t\t\t\t\t}\n\
\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n\t\"friends\" { \"10\" { \"LaunchOptions\" \"nope\" } }\n}\n";

    #[test]
    fn reads_only_the_apps_entry() {
        assert_eq!(read_options(CFG, 10).as_deref(), Some(""));
        assert_eq!(read_options(CFG, 20).as_deref(), Some("gamemoderun %command% -x \"y\""));
        assert_eq!(read_options(CFG, 30), None);
    }

    #[test]
    fn writes_in_place_and_inserts_with_matching_indent() {
        let t = write_options(CFG, 10, "a \"b\" %command%").unwrap();
        assert_eq!(read_options(&t, 10).as_deref(), Some("a \"b\" %command%"));
        assert!(t.contains("\t\t\t\t\t\t\"LaunchOptions\"\t\t\"a \\\"b\\\" %command%\"\n\t\t\t\t\t}"), "{t}");
        assert_eq!(read_options(&t, 20), read_options(CFG, 20));
        let t2 = write_options(CFG, 20, "x").unwrap();
        assert_eq!(t2.len(), CFG.len() - "gamemoderun %command% -x \\\"y\\\"".len() + 1);
        assert!(t2.contains("\"friends\" { \"10\" { \"LaunchOptions\" \"nope\" } }"));
    }

    #[test]
    fn all_options_in_one_pass() {
        let m = all_options(CFG);
        assert_eq!(m.len(), 1);
        assert_eq!(m.get(&20).map(String::as_str), Some("gamemoderun %command% -x \"y\""));
    }

    #[test]
    fn launch_lines_get_the_launcher_once() {
        let l = line_with_launcher("PROTON_X=1 gamemoderun %command% -dx11");
        assert!(l.starts_with("PROTON_X=1 gamemoderun "), "{l}");
        assert!(l.ends_with(&format!("{}steamtimizer-launch %command% -dx11", std::path::MAIN_SEPARATOR)), "{l}");
        assert_eq!(line_with_launcher(&l), l);
        assert!(line_with_launcher("").ends_with("steamtimizer-launch %command%"));
        let mut back = LaunchLine::parse(&l);
        back.set_launcher(false);
        assert_eq!(back.render(), "PROTON_X=1 gamemoderun %command% -dx11");
        let mut empty = LaunchLine::parse(&line_with_launcher(""));
        empty.set_launcher(false);
        assert_eq!(empty.render(), "");
    }

    #[test]
    fn shell_words_keep_argument_quotes() {
        assert_eq!(shell_words("-dx11 \"-name=a b\" K=\"v w\" 'x y'"), vec!["-dx11", "\"-name=a b\"", "K=v w", "'x y'"]);
        assert_eq!(argv_words("-dx11 -name=\"a b\" '' x\\ y"), vec!["-dx11", "-name=a b", "", "x y"]);
    }
}
