//! One-click install of the open-source frame-generation layers, OpenFG and FrameFlux, for the current user (no root).
//!
//! Both are Vulkan implicit layers: a shared library plus a JSON manifest in `~/.local/share/vulkan/implicit_layer.d/`, which
//! makes the Vulkan loader offer the layer to every game (each one stays inactive until its environment variable switches it on).
//!
//! - **FrameFlux** (LGPL-2.1) publishes prebuilt Linux x86-64 layers. The installer picks the build for this CPU (x86-64-v4, v3
//!   or v2), downloads it from the project's latest GitHub release and checks it against the SHA-256 GitHub lists for it.
//! - **OpenFG** (MIT) publishes no binaries, so the installer downloads the newest commit of its `main` branch and builds it
//!   with CMake, as the project's own `scripts/install-local.sh` does. That needs a C++ compiler, CMake, Ninja, glslc,
//!   glslangValidator and Python 3; what's missing is named with the command that installs it.
//!
//! Everything goes in `~/.local/share/fg-layers/<tool>/` with an `install.toml` record, and the manifest points there by
//! absolute path, so removing it is two deletions. A copy installed some other way (a distro package, the project's own
//! script) is detected and left alone: the installer never installs a second one next to it.
//!
//! Shared by Steamtimizer and Arktimizer: keep this file identical in both (std, anyhow, serde, serde_json, sha2, toml only).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    OpenFg,
    FrameFlux,
}

impl Tool {
    pub const ALL: [Tool; 2] = [Tool::OpenFg, Tool::FrameFlux];

    pub fn id(self) -> &'static str {
        match self {
            Tool::OpenFg => "openfg",
            Tool::FrameFlux => "frameflux",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Tool::OpenFg => "OpenFG",
            Tool::FrameFlux => "FrameFlux",
        }
    }
    pub fn parse(s: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.id().eq_ignore_ascii_case(s.trim()) || t.name().eq_ignore_ascii_case(s.trim()))
    }
    pub fn repo(self) -> &'static str {
        match self {
            Tool::OpenFg => "sky-is-green/openfg",
            Tool::FrameFlux => "Project-BIG-official/FrameFlux",
        }
    }
    pub fn url(self) -> String {
        format!("https://github.com/{}", self.repo())
    }
    pub fn license(self) -> &'static str {
        match self {
            Tool::OpenFg => "MIT",
            Tool::FrameFlux => "LGPL-2.1",
        }
    }
    /// What clicking Install does, in a few words.
    pub fn how(self) -> &'static str {
        match self {
            Tool::OpenFg => "Builds the newest version from source (a few minutes; needs build tools).",
            Tool::FrameFlux => "Downloads the prebuilt layer for your CPU (under 1 MB), checked against GitHub's SHA-256.",
        }
    }
    /// The layer's name in its Vulkan manifest.
    fn layer_name(self) -> &'static str {
        match self {
            Tool::OpenFg => "VK_LAYER_OPENFG_frame_generation",
            Tool::FrameFlux => "VK_LAYER_PROJECTBIG_FrameFlux",
        }
    }
    /// The manifest's file name, as each project's own installer names it.
    fn manifest_file(self) -> &'static str {
        match self {
            Tool::OpenFg => "VkLayer_OPENFG_frame_generation.json",
            Tool::FrameFlux => "VkLayer_projectbig_frameflux.json",
        }
    }
}

impl std::fmt::Display for Tool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// What was installed, kept next to it as `install.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub tool: String,
    /// FrameFlux: the release tag. OpenFG: `main <commit>` and the commit date.
    pub version: String,
    /// Where it came from: the release asset or source tarball URL.
    pub source: String,
    /// SHA-256 of the download (checked against GitHub's for FrameFlux; recorded for OpenFG's source tarball).
    pub sha256: String,
    /// The app that installed it (Steamtimizer or Arktimizer); either can update or remove it.
    pub installed_by: String,
    pub installed_at: u64,
    pub library: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Missing,
    /// Installed by this module (from either app).
    Managed(Record),
    /// Installed some other way; this manifest registers it.
    External(PathBuf),
}

impl State {
    pub fn installed(&self) -> bool {
        !matches!(self, State::Missing)
    }
    /// One line for a status page.
    pub fn describe(&self) -> String {
        match self {
            State::Missing => "not installed".into(),
            State::Managed(r) => format!("{} (installed by {})", r.version, r.installed_by),
            State::External(p) => format!("installed outside ({})", p.display()),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Paths

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

/// `~/.local/share/fg-layers`: everything this module installs.
pub fn root() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("fg-layers")
}

pub fn tool_dir(t: Tool) -> PathBuf {
    root().join(t.id())
}

fn record_path(t: Tool) -> PathBuf {
    tool_dir(t).join("install.toml")
}

/// The build log (OpenFG) or download log, kept after the install for troubleshooting.
pub fn log_path(t: Tool) -> PathBuf {
    tool_dir(t).join("install.log")
}

/// The per-user implicit layer folder the Vulkan loader reads.
fn user_layer_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("vulkan/implicit_layer.d")
}

fn user_manifest(t: Tool) -> PathBuf {
    user_layer_dir().join(t.manifest_file())
}

/// Every folder the Vulkan loader takes implicit layers from.
fn layer_dirs() -> Vec<PathBuf> {
    let mut v = vec![user_layer_dir(), home().join(".local/share/vulkan/implicit_layer.d")];
    let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(dirs.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("vulkan/implicit_layer.d")));
    v.extend(
        ["/etc/vulkan/implicit_layer.d", "/usr/local/share/vulkan/implicit_layer.d", "/usr/share/vulkan/implicit_layer.d"]
            .map(PathBuf::from),
    );
    let mut seen = Vec::new();
    v.retain(|d| {
        let new = !seen.contains(d);
        seen.push(d.clone());
        new
    });
    v
}

// ---------------------------------------------------------------------------------------------------------------------
// Detection

/// The layers a manifest declares: (name, library_path). Handles both `"layer"` and `"layers"` forms.
fn manifest_layers(json: &serde_json::Value) -> Vec<(String, String)> {
    let one = |l: &serde_json::Value| {
        Some((l.get("name")?.as_str()?.to_string(), l.get("library_path").and_then(|p| p.as_str()).unwrap_or("").to_string()))
    };
    match (json.get("layer"), json.get("layers").and_then(|l| l.as_array())) {
        (Some(l), _) => one(l).into_iter().collect(),
        (None, Some(ls)) => ls.iter().filter_map(one).collect(),
        _ => Vec::new(),
    }
}

/// Which tool a manifest registers, if any.
fn manifest_tool(file_name: &str, json: &serde_json::Value) -> Option<(Tool, String)> {
    for (name, lib) in manifest_layers(json) {
        if let Some(t) = Tool::ALL.into_iter().find(|t| t.layer_name().eq_ignore_ascii_case(&name)) {
            return Some((t, lib));
        }
    }
    // Older or renamed builds: fall back to the file name.
    let f = file_name.to_ascii_lowercase();
    let lib = manifest_layers(json).into_iter().next().map(|x| x.1).unwrap_or_default();
    Tool::ALL.into_iter().find(|t| f.contains(t.id())).map(|t| (t, lib))
}

fn read_record(t: Tool) -> Option<Record> {
    toml::from_str(&fs::read_to_string(record_path(t)).ok()?).ok()
}

/// Is the tool installed, and by whom?
pub fn state(t: Tool) -> State {
    let mut external = None;
    for dir in layer_dirs() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let Some(json) = fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else {
                continue;
            };
            let Some((tool, lib)) = manifest_tool(&e.file_name().to_string_lossy(), &json) else { continue };
            if tool != t {
                continue;
            }
            if Path::new(&lib).starts_with(tool_dir(t))
                && let Some(r) = read_record(t)
            {
                return State::Managed(r);
            }
            external.get_or_insert(path);
        }
    }
    external.map_or(State::Missing, State::External)
}

// ---------------------------------------------------------------------------------------------------------------------
// Helpers

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn on_path(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// A log of what the install did, also passed to the caller's progress callback line by line.
struct Log<'a> {
    file: Option<fs::File>,
    progress: &'a mut dyn FnMut(&str),
}

impl Log<'_> {
    fn step(&mut self, s: &str) {
        (self.progress)(s);
        self.raw(&format!("== {s}\n"));
    }
    fn raw(&mut self, s: &str) {
        if let Some(f) = &mut self.file {
            let _ = f.write_all(s.as_bytes());
        }
    }
}

fn curl() -> Command {
    let mut c = Command::new("curl");
    // HTTPS only, follow GitHub's redirects to its CDN, fail on HTTP errors.
    c.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "2", "--connect-timeout", "20"]);
    c
}

fn get_json(url: &str) -> Result<serde_json::Value> {
    let out = curl()
        .args(["--max-time", "60", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: fg-layers-installer", url])
        .output()
        .context("running curl")?;
    if !out.status.success() {
        bail!("couldn't reach {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    serde_json::from_slice(&out.stdout).with_context(|| format!("reading the answer from {url}"))
}

fn download(url: &str, dest: &Path) -> Result<()> {
    let out = curl().args(["--max-time", "900", "-o"]).arg(dest).arg(url).output().context("running curl")?;
    if !out.status.success() {
        bail!("download failed ({url}): {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

fn sha256_file(p: &Path) -> Result<String> {
    let mut h = Sha256::new();
    let mut f = fs::File::open(p)?;
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Run a command with its output going to the log; on failure, the last lines of output go into the error.
fn run_logged(log: &mut Log, cmd: &mut Command, what: &str) -> Result<()> {
    log.raw(&format!("$ {cmd:?}\n"));
    let out = cmd.stdin(Stdio::null()).output().with_context(|| format!("couldn't start {what}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    log.raw(&text);
    if !out.status.success() {
        let tail: Vec<&str> = text.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
        bail!("{what} failed:\n{}", tail.join("\n"));
    }
    Ok(())
}

fn write_atomic(p: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(p.parent().context("no parent folder")?)?;
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, p).with_context(|| format!("writing {}", p.display()))
}

/// Make a version usable as a folder name.
fn dir_name(v: &str) -> String {
    let s: String = v.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
    // Never "", "." or "..", and never hidden (the installer's own work folders start with a dot).
    if s.is_empty() || s.starts_with('.') { format!("v{s}") } else { s }
}

/// The highest x86-64 microarchitecture level the CPU supports, from `/proc/cpuinfo` flags.
fn cpu_level(flags: &str) -> u8 {
    let has = |f: &str| flags.split_whitespace().any(|x| x == f);
    if ["avx512f", "avx512bw", "avx512cd", "avx512dq", "avx512vl"].iter().all(|f| has(f)) {
        4
    } else if ["avx2", "bmi1", "bmi2", "fma", "movbe"].iter().all(|f| has(f)) {
        3
    } else {
        2
    }
}

fn this_cpu_level() -> u8 {
    let flags = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("flags")).map(String::from))
        .unwrap_or_default();
    cpu_level(&flags)
}

/// The archive member named `file` (at the top or one folder down), refusing absolute or `..` paths.
fn pick_member<'a>(members: &'a [String], file: &str) -> Option<&'a str> {
    members
        .iter()
        .map(String::as_str)
        .filter(|m| !m.starts_with('/') && !m.split('/').any(|c| c == ".."))
        .find(|m| *m == file || m.rsplit('/').next() == Some(file) && m.matches('/').count() <= 1)
}

fn list_tar(archive: &Path) -> Result<Vec<String>> {
    let out = Command::new("tar").arg("-tzf").arg(archive).output().context("running tar")?;
    if !out.status.success() {
        bail!("the download isn't a valid archive: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect())
}

/// Delete other versions in the tool's folder (a running game keeps its already-loaded copy).
fn prune(t: Tool, keep: &Path) {
    let Ok(rd) = fs::read_dir(tool_dir(t)) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && p != keep {
            let _ = fs::remove_dir_all(&p);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Build tools (OpenFG)

/// Build tools OpenFG needs that aren't on PATH.
pub fn build_tools_missing() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = ["cmake", "ninja", "glslc", "glslangValidator", "python3"].into_iter().filter(|p| !on_path(p)).collect();
    if !["c++", "g++", "clang++"].iter().any(|p| on_path(p)) {
        v.push("a C++ compiler");
    }
    v
}

/// The command that installs OpenFG's build tools on this distribution.
pub fn build_tools_hint() -> String {
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let field = |k: &str| {
        os.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).map(|v| v.trim_matches('"').to_ascii_lowercase()).unwrap_or_default()
    };
    let ids = format!("{} {}", field("ID"), field("ID_LIKE"));
    let has = |x: &str| ids.split_whitespace().any(|w| w == x);
    if has("steamos") || has("bazzite") {
        "SteamOS and image-based systems don't ship build tools: build OpenFG inside a distrobox, or use FrameFlux, which needs none."
            .into()
    } else if has("arch") {
        "sudo pacman -S --needed base-devel cmake ninja shaderc glslang python".into()
    } else if has("debian") || has("ubuntu") {
        "sudo apt install build-essential cmake ninja-build glslc glslang-tools python3".into()
    } else if has("fedora") || has("rhel") {
        "sudo dnf install gcc-c++ cmake ninja-build glslc glslang python3".into()
    } else if has("suse") || has("opensuse") {
        "sudo zypper install gcc-c++ cmake ninja shaderc glslang-devel python3".into()
    } else {
        "Install a C++ compiler, CMake, Ninja, shaderc (glslc), glslang and Python 3 with your package manager.".into()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Install and remove

/// Install `t`, or update it to the newest version if this module installed it before. `installed_by` names the app;
/// `progress` receives a short line at each step. Returns what was installed.
pub fn install(t: Tool, installed_by: &str, progress: &mut dyn FnMut(&str)) -> Result<Record> {
    if let State::External(p) = state(t) {
        bail!("{t} is already installed outside {installed_by} ({}). Update or remove it the way you installed it.", p.display());
    }
    if !cfg!(target_os = "linux") {
        bail!("{t} is a Linux Vulkan layer; it can't be installed on this system.");
    }
    if std::env::consts::ARCH != "x86_64" {
        bail!("{t} can only be installed automatically on x86-64 PCs.");
    }
    for p in ["curl", "tar"] {
        if !on_path(p) {
            bail!("installing {t} needs `{p}`, which isn't installed.");
        }
    }
    fs::create_dir_all(tool_dir(t))?;
    let file = fs::File::create(log_path(t)).ok();
    let mut log = Log { file, progress };
    log.raw(&format!("{t} install by {installed_by}, {}\n", now()));
    let r = match t {
        Tool::FrameFlux => install_frameflux(&mut log, installed_by),
        Tool::OpenFg => install_openfg(&mut log, installed_by),
    };
    if let Err(e) = &r {
        log.raw(&format!("FAILED: {e:#}\n"));
        // Leave nothing half-done behind: no record and no manifest means "not installed" (the log stays for reading).
        if read_record(t).is_none() {
            let _ = fs::remove_file(user_manifest(t));
        }
    }
    r
}

fn finish(t: Tool, log: &mut Log, rec: &Record, manifest: &serde_json::Value, keep: &Path) -> Result<()> {
    log.step("Registering the Vulkan layer");
    write_atomic(&user_manifest(t), serde_json::to_string_pretty(manifest)?.as_bytes())?;
    write_atomic(&record_path(t), toml::to_string_pretty(rec)?.as_bytes())?;
    prune(t, keep);
    log.raw(&format!("installed {} at {}\nmanifest {}\n", rec.version, rec.library.display(), user_manifest(t).display()));
    Ok(())
}

/// FrameFlux's manifest, as its own installer writes it, pointing at our copy.
fn frameflux_manifest(lib: &Path) -> serde_json::Value {
    serde_json::json!({
        "file_format_version": "1.2.0",
        "layer": {
            "name": Tool::FrameFlux.layer_name(),
            "type": "GLOBAL",
            "library_path": lib.display().to_string(),
            "api_version": "1.3.0",
            "implementation_version": "1",
            "description": "ProjectBig FrameFlux: Universal Adaptive Frame Generation Runtime",
            "enable_environment": { "ENABLE_FRAMEFLUX": "1" },
            "disable_environment": { "DISABLE_FRAMEFLUX": "1" }
        }
    })
}

fn install_frameflux(log: &mut Log, by: &str) -> Result<Record> {
    let t = Tool::FrameFlux;
    log.step("Looking up FrameFlux's latest release");
    let rel = get_json(&format!("https://api.github.com/repos/{}/releases/latest", t.repo()))?;
    let tag = rel["tag_name"].as_str().context("the release has no tag")?.to_string();
    let assets = rel["assets"].as_array().cloned().unwrap_or_default();
    let level = this_cpu_level();
    let asset = (2..=level)
        .rev()
        .find_map(|lv| {
            let name = format!("PB-FrameFlux-x86-64-v{lv}.tar.gz");
            assets.iter().find(|a| a["name"].as_str() == Some(name.as_str())).cloned()
        })
        .with_context(|| format!("release {tag} has no Linux build for this CPU (x86-64-v{level})"))?;
    let name = asset["name"].as_str().unwrap_or_default().to_string();
    let url = asset["browser_download_url"].as_str().context("the asset has no download link")?.to_string();
    let want = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .with_context(|| format!("GitHub lists no checksum for {name}, so it can't be checked and wasn't installed"))?
        .to_ascii_lowercase();

    let work = tool_dir(t).join(format!(".work-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;
    let result = (|| -> Result<Record> {
        log.step(&format!("Downloading {name} ({tag})"));
        let archive = work.join(&name);
        download(&url, &archive)?;
        let got = sha256_file(&archive)?;
        if got != want {
            bail!("{name} doesn't match GitHub's checksum (got {got}, expected {want}); nothing was installed");
        }
        log.raw(&format!("sha256 {got} ok\n"));
        log.step("Unpacking");
        let members = list_tar(&archive)?;
        let lib_member = pick_member(&members, "libVkLayer_projectbig_frameflux.so").context("the archive has no layer library")?;
        let mut wanted = vec![lib_member.to_string()];
        if let Some(l) = pick_member(&members, "LICENSE") {
            wanted.push(l.to_string());
        }
        let mut tar = Command::new("tar");
        tar.arg("-xzf").arg(&archive).arg("-C").arg(&work).args(["--no-same-owner", "--"]).args(&wanted);
        run_logged(log, &mut tar, "unpacking")?;
        let dest = tool_dir(t).join(dir_name(&tag));
        let _ = fs::remove_dir_all(&dest);
        fs::create_dir_all(&dest)?;
        let lib = dest.join("libVkLayer_projectbig_frameflux.so");
        fs::copy(work.join(lib_member), &lib)?;
        if let Some(l) = wanted.get(1) {
            let _ = fs::copy(work.join(l), dest.join("LICENSE"));
        }
        let rec = Record {
            tool: t.id().into(),
            version: tag.clone(),
            source: url.clone(),
            sha256: got,
            installed_by: by.into(),
            installed_at: now(),
            library: lib.clone(),
        };
        fs::remove_dir_all(&work)?;
        finish(t, log, &rec, &frameflux_manifest(&lib), &dest)?;
        Ok(rec)
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

fn install_openfg(log: &mut Log, by: &str) -> Result<Record> {
    let t = Tool::OpenFg;
    let missing = build_tools_missing();
    if !missing.is_empty() {
        bail!("OpenFG is built from source and needs: {}.\n{}", missing.join(", "), build_tools_hint());
    }
    log.step("Looking up OpenFG's newest version");
    let c = get_json(&format!("https://api.github.com/repos/{}/commits/main", t.repo()))?;
    let sha = c["sha"].as_str().filter(|s| s.len() >= 12 && s.chars().all(|c| c.is_ascii_hexdigit())).context("no commit found")?;
    let date: String = c["commit"]["committer"]["date"].as_str().unwrap_or("").chars().take(10).collect();
    let version = format!("main {} ({date})", &sha[..7]);
    if let Some(r) = read_record(t)
        && r.version == version
        && r.library.is_file()
        && user_manifest(t).is_file()
    {
        log.step("Already the newest version");
        return Ok(r);
    }

    let cache = xdg("XDG_CACHE_HOME", ".cache").join("fg-layers").join(format!("openfg-{}", &sha[..12]));
    let _ = fs::remove_dir_all(&cache);
    fs::create_dir_all(&cache)?;
    let result = (|| -> Result<Record> {
        let url = format!("https://codeload.github.com/{}/tar.gz/{sha}", t.repo());
        log.step(&format!("Downloading the source ({})", &sha[..7]));
        let archive = cache.join("src.tar.gz");
        download(&url, &archive)?;
        let got = sha256_file(&archive)?;
        log.raw(&format!("sha256 {got}\n"));
        let members = list_tar(&archive)?;
        if members.iter().any(|m| m.starts_with('/') || m.split('/').any(|c| c == "..")) {
            bail!("the source archive contains unsafe paths; nothing was installed");
        }
        let top = members.first().and_then(|m| m.split('/').next()).context("empty source archive")?.to_string();
        let mut tar = Command::new("tar");
        tar.arg("-xzf").arg(&archive).arg("-C").arg(&cache).arg("--no-same-owner");
        run_logged(log, &mut tar, "unpacking")?;
        let src = cache.join(&top);
        let build = cache.join("build");
        let prefix = tool_dir(t).join(&sha[..12]);
        let _ = fs::remove_dir_all(&prefix);
        let jobs = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).to_string();

        log.step("Configuring the build");
        let mut cfg = Command::new("cmake");
        cfg.arg("-S").arg(&src).arg("-B").arg(&build).args(["-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release"]);
        run_logged(log, &mut cfg, "CMake")?;
        log.step("Compiling OpenFG (this takes a few minutes)");
        let mut b = Command::new("cmake");
        b.arg("--build").arg(&build).args(["-j", &jobs]);
        run_logged(log, &mut b, "the build")?;
        log.step("Installing");
        let mut i = Command::new("cmake");
        i.arg("--install").arg(&build).arg("--prefix").arg(&prefix);
        run_logged(log, &mut i, "cmake --install")?;

        let lib = ["lib", "lib64"]
            .iter()
            .map(|d| prefix.join(d).join("libopenfg-layer.so"))
            .find(|p| p.is_file())
            .context("the build finished but produced no layer library")?;
        // Use the manifest the build made (its fields follow the code), pointed at our copy by absolute path.
        let built = prefix.join("share/vulkan/implicit_layer.d").join(t.manifest_file());
        let mut manifest: serde_json::Value =
            fs::read_to_string(&built).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| {
                serde_json::json!({
                    "file_format_version": "1.1.0",
                    "layer": {
                        "name": t.layer_name(), "type": "GLOBAL", "api_version": "1.3.0", "implementation_version": "0.1.0",
                        "description": "openfg frame generation layer", "disable_environment": { "DISABLE_OPENFG": "1" }
                    }
                })
            });
        manifest["layer"]["library_path"] = serde_json::Value::String(lib.display().to_string());

        // OpenFG's own installer writes a default config (frame generation off) when there's none; do the same.
        let cfg_home = xdg("XDG_CONFIG_HOME", ".config").join("openfg/conf.toml");
        let cli = prefix.join("bin/openfg-cli");
        if std::env::var_os("OPENFG_CONFIG").is_none() && !cfg_home.exists() && cli.is_file() {
            let _ = run_logged(log, Command::new(&cli).arg("init"), "openfg-cli init");
        }
        let rec = Record {
            tool: t.id().into(),
            version: version.clone(),
            source: url,
            sha256: got,
            installed_by: by.into(),
            installed_at: now(),
            library: lib,
        };
        finish(t, log, &rec, &manifest, &prefix)?;
        Ok(rec)
    })();
    let _ = fs::remove_dir_all(&cache);
    result
}

/// Remove a tool this module installed. A copy installed another way is left alone (an error says where it is).
pub fn uninstall(t: Tool) -> Result<()> {
    match state(t) {
        State::Missing => Ok(()),
        State::External(p) => bail!("{t} wasn't installed from here ({}); remove it the way you installed it.", p.display()),
        State::Managed(_) => {
            let m = user_manifest(t);
            let ours = fs::read_to_string(&m)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|j| manifest_tool(t.manifest_file(), &j))
                .is_some_and(|(_, lib)| Path::new(&lib).starts_with(tool_dir(t)));
            if ours {
                fs::remove_file(&m).with_context(|| format!("removing {}", m.display()))?;
            }
            fs::remove_dir_all(tool_dir(t)).with_context(|| format!("removing {}", tool_dir(t).display()))?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_levels_follow_the_flags() {
        assert_eq!(cpu_level("fpu sse4_2 popcnt"), 2);
        assert_eq!(cpu_level("sse4_2 avx avx2 bmi1 bmi2 fma movbe"), 3);
        assert_eq!(cpu_level("avx2 bmi1 bmi2 fma movbe avx512f avx512bw avx512cd avx512dq avx512vl"), 4);
        assert_eq!(cpu_level("avx2 bmi1 bmi2 fma"), 2, "x86-64-v3 also needs MOVBE");
    }

    #[test]
    fn picks_archive_members_safely() {
        let m: Vec<String> =
            ["PB-FrameFlux-x86-64-v3/", "PB-FrameFlux-x86-64-v3/LICENSE", "PB-FrameFlux-x86-64-v3/libVkLayer_projectbig_frameflux.so"]
                .map(String::from)
                .to_vec();
        assert_eq!(
            pick_member(&m, "libVkLayer_projectbig_frameflux.so"),
            Some("PB-FrameFlux-x86-64-v3/libVkLayer_projectbig_frameflux.so")
        );
        assert_eq!(pick_member(&m, "LICENSE"), Some("PB-FrameFlux-x86-64-v3/LICENSE"));
        let bad: Vec<String> = ["../x/libVkLayer_projectbig_frameflux.so", "/abs/LICENSE", "a/b/c/LICENSE"].map(String::from).to_vec();
        assert_eq!(pick_member(&bad, "libVkLayer_projectbig_frameflux.so"), None);
        assert_eq!(pick_member(&bad, "LICENSE"), None);
    }

    #[test]
    fn recognises_manifests_by_layer_name() {
        let ff = frameflux_manifest(Path::new("/x/lib.so"));
        assert_eq!(manifest_tool("whatever.json", &ff), Some((Tool::FrameFlux, "/x/lib.so".into())));
        let ofg =
            serde_json::json!({"layer": {"name": "VK_LAYER_OPENFG_frame_generation", "library_path": "../../../lib/libopenfg-layer.so"}});
        assert_eq!(manifest_tool("a.json", &ofg).map(|x| x.0), Some(Tool::OpenFg));
        let lsfg = serde_json::json!({"layer": {"name": "VK_LAYER_LSFGVK_frame_generation", "library_path": "liblsfg-vk-layer.so"}});
        assert_eq!(manifest_tool("VkLayer_LSFGVK_frame_generation.json", &lsfg), None);
        let many = serde_json::json!({"layers": [{"name": "X", "library_path": "x.so"}, {"name": "VK_LAYER_PROJECTBIG_FrameFlux", "library_path": "f.so"}]});
        assert_eq!(manifest_tool("m.json", &many), Some((Tool::FrameFlux, "f.so".into())));
    }

    #[test]
    fn versions_become_safe_folder_names() {
        assert_eq!(dir_name("v2.1,v1.2"), "v2.1_v1.2");
        assert_eq!(dir_name("../evil"), "v.._evil");
        assert_eq!(dir_name(".."), "v..");
        assert_eq!(dir_name(""), "v");
        assert!(!dir_name("a/b").contains('/'));
    }

    #[test]
    fn tools_parse_by_id_or_name() {
        assert_eq!(Tool::parse("openfg"), Some(Tool::OpenFg));
        assert_eq!(Tool::parse(" FrameFlux "), Some(Tool::FrameFlux));
        assert_eq!(Tool::parse("lsfg"), None);
    }
}
