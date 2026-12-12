//! Everything that changes the app's state: saving lsfg-vk profiles and launch settings, the launcher, benchmarks, ticks.

use std::time::{Duration, Instant};

use iced::{Task, window};

use steamtimizer_core::fglayers::{self, Tool};
use steamtimizer_core::launch::{self, Engine, Launch};
use steamtimizer_core::lsfg::{self, Config, PRESETS, Settings};
use steamtimizer_core::steamcfg::{self, shell_words};
use steamtimizer_core::{bench, diag, mangohud, steam, util};

use super::{App, Change, LaunchEdit, Message, Page, Tab, ToastKind, ToolEvent, mtime};

/// Run blocking work on a thread and hand the result back to iced.
fn background<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> impl Future<Output = T> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    async move { rx.await.expect("worker thread ended") }
}

/// `KEY=VALUE KEY2="a b"` → map (words without a valid `KEY=` are skipped).
pub fn parse_env(s: &str) -> std::collections::BTreeMap<String, String> {
    shell_words(s)
        .into_iter()
        .filter_map(|w| {
            let (k, v) = w.split_once('=')?;
            (!k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

pub fn render_env(m: &std::collections::BTreeMap<String, String>) -> String {
    m.iter()
        .map(|(k, v)| if v.contains(char::is_whitespace) { format!("{k}=\"{v}\"") } else { format!("{k}={v}") })
        .collect::<Vec<_>>()
        .join(" ")
}

impl App {
    pub(super) fn toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toast = Some((msg.into(), kind, Instant::now()));
    }

    pub(super) fn select(&mut self, id: u32) {
        self.selected = Some(id);
        self.draft = None;
        let l = self.launch_for(id);
        self.env_text = render_env(&l.env);
        self.args_text = l.args.clone();
        self.steam_options = steamcfg::launch_options(id);
    }

    /// Apply a change to a copy of the lsfg-vk config, validate and save it; keep the old one if anything fails.
    fn edit(&mut self, ok: impl Into<String>, f: impl FnOnce(&mut Config) -> anyhow::Result<()>) -> bool {
        let Ok(cfg) = &self.cfg else {
            self.toast("The lsfg-vk config couldn't be read, so nothing was changed. See Settings.", ToastKind::Error);
            return false;
        };
        let mut next = cfg.clone();
        match f(&mut next).and_then(|_| next.save(self.session_backup.is_none())) {
            Ok(report) => {
                if let Some(b) = report.backed_up {
                    self.session_backup = Some(b);
                }
                next.existed = true;
                self.cfg_mtime = mtime(&next.path);
                self.cfg = Ok(next);
                self.toast(ok, ToastKind::Ok);
                true
            }
            Err(e) => {
                self.toast(format!("{e:#}"), ToastKind::Error);
                false
            }
        }
    }

    fn set_selected(&mut self, s: Settings, what: &str, kind: Change) {
        let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return };
        let kind = if self.settings_for(g.appid).is_none() { Change::Enable } else { kind };
        if self.edit("", |c| c.set_game(g.appid, &g.name, &s)) {
            self.refresh_mangohud(g.appid);
            let live = self.live_note(g.appid, kind);
            self.toast(format!("{}: {what}.{live}", g.name), ToastKind::Ok);
        }
    }

    fn update_selected(&mut self, change: impl FnOnce(&mut Settings), what: &str, kind: Change) {
        let Some(id) = self.selected else { return };
        let mut s = self.settings_for(id).unwrap_or(PRESETS[0].settings);
        change(&mut s);
        self.set_selected(s, what, kind);
    }

    pub(super) fn reload_config(&mut self) {
        let path = util::lsfg_config_path();
        self.cfg_mtime = mtime(&path);
        self.cfg = Config::load(&path).map_err(|e| format!("{e:#}"));
    }

    /// Change the selected game's launch settings and save them (no toast: the panel shows the result).
    fn edit_launch(&mut self, e: LaunchEdit) {
        let Some(id) = self.selected else { return };
        let mut l = self.launch_for(id);
        match e {
            LaunchEdit::Scaling(b) => l.scaling.enabled = b,
            LaunchEdit::RenderPct(p) => l.scaling.render_pct = p,
            LaunchEdit::Filter(f) => l.scaling.filter = f,
            LaunchEdit::Sharpness(s) => l.scaling.sharpness = s,
            LaunchEdit::Fit(f) => l.scaling.fit = f,
            LaunchEdit::Fullscreen(b) => l.scaling.fullscreen = b,
            LaunchEdit::GrabCursor(b) => l.scaling.grab_cursor = b,
            LaunchEdit::Vrr(b) => l.scaling.adaptive_sync = b,
            LaunchEdit::Hdr(b) => l.hdr = b,
            LaunchEdit::Cap(c) => {
                l.cap = c;
                if c == launch::Cap::Custom && l.cap_fps == 0 {
                    l.cap_fps = self.status.refresh().map_or(60, |hz| hz / 2);
                }
            }
            LaunchEdit::CapFps(f) => l.cap_fps = f,
            LaunchEdit::Hud(h) => l.hud = h,
            LaunchEdit::GameMode(b) => l.gamemode = b,
            LaunchEdit::Dgpu(b) => l.dgpu = b,
            LaunchEdit::Ntsync(b) => l.ntsync = b,
            LaunchEdit::Wow64(b) => l.wow64 = b,
            LaunchEdit::Wayland(b) => l.wayland = b,
            LaunchEdit::HudLayout(x) => l.hud_layout = x,
            LaunchEdit::HudPosition(x) => l.hud_position = x,
            LaunchEdit::Env(t) => {
                l.env = parse_env(&t);
                self.env_text = t;
            }
            LaunchEdit::Args(t) => {
                l.args = t.clone();
                self.args_text = t;
            }
            LaunchEdit::Reset => {
                l = Launch::default();
                self.env_text.clear();
                self.args_text.clear();
            }
        }
        self.save_launch(id, l);
    }

    /// Save a game's launch settings (and keep its MangoHud config in step). False if saving failed.
    fn save_launch(&mut self, id: u32, l: Launch) -> bool {
        self.store.set(id, l);
        if let Err(e) = self.store.save() {
            self.toast(format!("Couldn't save launch settings: {e:#}"), ToastKind::Error);
            return false;
        }
        self.refresh_mangohud(id);
        true
    }

    /// What the selected game still needs for an open-source engine to work, as a sentence to append to a toast.
    fn engine_needs(&self, id: u32, e: Engine) -> String {
        let mut v = Vec::new();
        if let Some(t) = e.tool()
            && !self.layer_state(t).installed()
        {
            v.push(format!("install {t}"));
        }
        if !self.with_launcher.contains(&id) {
            v.push("add the launcher (Scaling & launch tab)".to_string());
        }
        if v.is_empty() { String::new() } else { format!(" To use it: {}.", v.join(" and ")) }
    }

    /// Switch the selected game to another frame-generation engine, keeping it on if it was on.
    fn set_engine(&mut self, e: Engine) {
        let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return };
        let mut l = self.launch_for(g.appid);
        if l.engine == e {
            return;
        }
        let lsfg = self.settings_for(g.appid);
        let was_on = match l.engine {
            Engine::Lsfg => lsfg.is_some(),
            _ => l.open_fg.enabled,
        };
        // Only one frame generator per game: lsfg-vk's profile goes when another engine takes over.
        if l.engine == Engine::Lsfg && lsfg.is_some() && !self.edit("", |c| c.disable_game(g.appid)) {
            return;
        }
        let from_mult = match l.engine {
            Engine::Lsfg => lsfg.map(|s| s.multiplier),
            _ => Some(l.open_fg.multiplier),
        };
        l.engine = e;
        if e == Engine::Lsfg {
            l.open_fg.enabled = false;
            if !self.save_launch(g.appid, l) {
                return;
            }
            if was_on {
                let mut s = PRESETS[0].settings;
                if let Some(m) = from_mult {
                    s.multiplier = m.clamp(lsfg::MIN_MULT, lsfg::MAX_MULT);
                }
                self.set_selected(s, "frame generation with lsfg-vk", Change::Enable);
            } else {
                self.toast(format!("{}: frame generation engine is now lsfg-vk.", g.name), ToastKind::Ok);
            }
            return;
        }
        l.open_fg.enabled = was_on;
        if let Some(m) = from_mult.filter(|m| *m >= 2) {
            l.open_fg.multiplier = m;
        }
        l.open_fg.multiplier = l.open_fg.multiplier.clamp(2, e.max_mult());
        if self.save_launch(g.appid, l) {
            let needs = self.engine_needs(g.appid, e);
            let live = if self.running.contains(&g.appid) { " Takes effect next time the game starts." } else { "" };
            self.toast(format!("{}: frame generation engine is now {e}.{live}{needs}", g.name), ToastKind::Ok);
        }
    }

    /// Change the selected game's OpenFG / FrameFlux settings.
    fn edit_open_fg(&mut self, f: impl FnOnce(&mut launch::OpenFg), what: &str) {
        let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return };
        let mut l = self.launch_for(g.appid);
        f(&mut l.open_fg);
        l.open_fg.multiplier = l.open_fg.multiplier.clamp(2, l.engine.max_mult());
        let e = l.engine;
        let on = l.open_fg.enabled;
        if self.save_launch(g.appid, l) {
            let needs = if on { self.engine_needs(g.appid, e) } else { String::new() };
            let live = if self.running.contains(&g.appid) { " Takes effect next time the game starts." } else { "" };
            self.toast(format!("{}: {e} {what}.{live}{needs}", g.name), ToastKind::Ok);
        }
    }

    /// Install (or update) or remove OpenFG / FrameFlux on a worker thread, reporting each step.
    fn run_tool(&mut self, t: Tool, remove: bool) -> Task<Message> {
        if self.installing.is_some() {
            return Task::none();
        }
        self.installing = Some((t, if remove { "Removing…".into() } else { "Starting…".into() }));
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            let r = if remove {
                fglayers::uninstall(t).map(|_| String::new())
            } else {
                let step = tx.clone();
                fglayers::install(t, "Steamtimizer", &mut |s| {
                    let _ = step.unbounded_send(ToolEvent::Step(s.to_string()));
                })
                .map(|r| r.version)
            };
            let _ = tx.unbounded_send(ToolEvent::Done(r.map_err(|e| format!("{e:#}"))));
        });
        Task::run(rx, move |ev| Message::ToolEvent(t, ev))
    }

    fn tool_event(&mut self, t: Tool, ev: ToolEvent) {
        match ev {
            ToolEvent::Step(s) => self.installing = Some((t, s)),
            ToolEvent::Done(r) => {
                self.installing = None;
                self.refresh_layers();
                match r {
                    Ok(v) if v.is_empty() => self.toast(format!("{t} removed."), ToastKind::Ok),
                    Ok(v) => self.toast(format!("{t} {v} is installed. Pick it per game in the Frame gen tab."), ToastKind::Ok),
                    Err(e) => self.toast(format!("{t}: {e}"), ToastKind::Error),
                }
            }
        }
    }

    /// Keep the game's MangoHud config in step with its settings, so a copied launch line (no launcher) shows the latest.
    /// The launcher rewrites it at every start anyway.
    fn refresh_mangohud(&mut self, id: u32) {
        let Some(g) = self.game(id) else { return };
        let l = self.launch_for(id);
        if l.hud == launch::Hud::Off {
            return;
        }
        if let Err(e) = mangohud::write_config(&l, &self.launch_ctx(g)) {
            self.toast(format!("Couldn't write the MangoHud config: {e:#}"), ToastKind::Error);
        }
    }

    fn copy_mangohud(&mut self) -> Task<Message> {
        let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return Task::none() };
        let l = self.launch_for(g.appid);
        let ctx = self.launch_ctx(&g);
        if let Err(e) = mangohud::write_config(&l, &ctx) {
            self.toast(format!("Couldn't write the MangoHud config: {e:#}"), ToastKind::Error);
            return Task::none();
        }
        let current = self.steam_options.first().map(|x| x.1.clone()).unwrap_or_default();
        let line = mangohud::steam_line(&l, &ctx, &current);
        self.toast(
            format!(
                "Copied {}'s launch options with MangoHud. In Steam: Properties → General → Launch options, replace what's there.",
                g.name
            ),
            ToastKind::Info,
        );
        iced::clipboard::write(line)
    }

    fn set_launcher(&mut self, on: bool) -> Task<Message> {
        let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return Task::none() };
        if on && let Ok(exe) = steamcfg::self_exe() {
            let _ = steamcfg::write_launcher(&exe);
        }
        match steamcfg::set_launcher(g.appid, on) {
            Ok(n) => {
                let what = if on { "added to" } else { "removed from" };
                self.toast(format!("{}: launcher {what} its Steam launch options ({n} account(s)).", g.name), ToastKind::Ok);
            }
            Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
        }
        self.with_launcher = steamcfg::games_with_launcher();
        self.steam_options = steamcfg::launch_options(g.appid);
        Task::none()
    }

    fn bench_next(&mut self) -> Task<Message> {
        if self.bench.current.is_some() || self.bench.queue.is_empty() {
            return Task::none();
        }
        let run = self.bench.queue.remove(0);
        self.bench.current = Some(run.clone());
        Task::perform(background(move || bench::run(run).map_err(|e| format!("{e:#}"))), Message::BenchDone)
    }

    fn bench_runs(&self, sweep: bool) -> Vec<bench::Run> {
        let (w, h) = self.bench.res.map(|r| (r.0, r.1)).unwrap_or((1920, 1080));
        let base = bench::Run {
            gpu: self.bench.gpu.clone(),
            width: w,
            height: h,
            multiplier: self.bench.mult,
            flow_scale: 1.0,
            performance_mode: false,
            seconds: 3,
        };
        if !sweep {
            return vec![bench::Run { seconds: 5, ..base }];
        }
        let mut v = Vec::new();
        for perf in [false, true] {
            for flow in [1.0, 0.75, 0.5] {
                v.push(bench::Run { flow_scale: flow, performance_mode: perf, ..base.clone() });
            }
        }
        v
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Nav(p) => {
                self.page = p;
                if p == Page::Activity {
                    self.launches = diag::all_launches();
                }
            }
            Message::Search(s) => self.search = s,
            Message::Filter(f) => self.filter = f,
            Message::Sort(s) => self.sort = s,
            Message::Select(id) => {
                if self.selected == Some(id) && self.page == Page::Games {
                    self.selected = None;
                } else {
                    self.select(id);
                }
                self.page = Page::Games;
            }
            Message::CloseDetail => self.selected = None,
            Message::Tab(t) => {
                self.tab = t;
                if t == Tab::Launch
                    && let Some(id) = self.selected
                {
                    self.steam_options = steamcfg::launch_options(id);
                }
            }
            Message::Enable(true) => self.update_selected(|_| {}, "frame generation ON", Change::Enable),
            Message::Enable(false) => {
                let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return Task::none() };
                let live = self.live_note(g.appid, Change::Disable);
                self.edit(format!("{}: frame generation off.{live}", g.name), |c| c.disable_game(g.appid));
            }
            Message::Preset(i) => {
                let p = &PRESETS[i];
                self.set_selected(p.settings, &format!("{} preset", p.name), Change::Live);
            }
            Message::Mult(m) => {
                self.update_selected(|s| s.multiplier = m.clamp(lsfg::MIN_MULT, lsfg::MAX_MULT), &format!("{m}x"), Change::Live)
            }
            Message::Pause(true) => self.update_selected(|s| s.multiplier = 1, "paused (1x)", Change::Live),
            Message::Pause(false) => self.update_selected(|s| s.multiplier = 2, "resumed at 2x", Change::Live),
            Message::Flow(f) => {
                if let Some(id) = self.selected {
                    let mut s = self.draft.or(self.settings_for(id)).unwrap_or(PRESETS[0].settings);
                    s.flow_scale = (f * 20.0).round() / 20.0;
                    self.draft = Some(s);
                }
            }
            Message::MultDrag(m) => {
                if let Some(id) = self.selected {
                    let mut s = self.draft.or(self.settings_for(id)).unwrap_or(PRESETS[0].settings);
                    s.multiplier = m.clamp(lsfg::MIN_MULT, lsfg::MAX_MULT);
                    self.draft = Some(s);
                }
            }
            Message::DraftDone => {
                if let Some(s) = self.draft.take() {
                    self.set_selected(s, &s.summary(), Change::Live);
                }
            }
            Message::Perf(b) => self.update_selected(
                |s| s.performance_mode = b,
                if b { "performance mode on" } else { "performance mode off" },
                Change::Live,
            ),
            Message::OverridePresent(b) => {
                self.update_selected(|s| s.override_present_mode = b, "V-Sync setting saved", Change::NextLaunch)
            }
            Message::PreserveSwapchain(b) => {
                self.update_selected(|s| s.preserve_swapchain_image_count = b, "swapchain setting saved", Change::NextLaunch)
            }
            Message::Split => {
                let Some(g) = self.selected.and_then(|id| self.game(id)).cloned() else { return Task::none() };
                if self.edit("", |c| c.split(g.appid, &g.name)) {
                    let live = self.live_note(g.appid, Change::Live);
                    self.toast(format!("{} now has its own profile.{live}", g.name), ToastKind::Ok);
                }
            }
            Message::Engine(e) => self.set_engine(e),
            Message::OpenFgOn(b) => self.edit_open_fg(|f| f.enabled = b, if b { "ON" } else { "off" }),
            Message::OpenFgMult(m) => self.edit_open_fg(|f| f.multiplier = m, &format!("{m}x")),
            Message::OpenFgPerf(b) => {
                self.edit_open_fg(|f| f.performance = b, if b { "performance mode on" } else { "performance mode off" })
            }
            Message::ToolInstall(t) => return self.run_tool(t, false),
            Message::ToolRemove(t) => return self.run_tool(t, true),
            Message::ToolEvent(t, ev) => self.tool_event(t, ev),
            Message::Launch(e) => self.edit_launch(e),
            Message::Launcher(on) => return self.set_launcher(on),
            Message::BenchGpu(g) => self.bench.gpu = Some(g),
            Message::BenchRes(r) => self.bench.res = Some(r),
            Message::BenchMult(m) => self.bench.mult = m,
            Message::BenchSweep | Message::BenchOne => {
                if self.bench.current.is_some() {
                    return Task::none();
                }
                self.bench.error = None;
                self.bench.results.clear();
                self.bench.queue = self.bench_runs(matches!(msg, Message::BenchSweep));
                return self.bench_next();
            }
            Message::BenchDone(r) => {
                self.bench.current = None;
                match r {
                    Ok(r) => self.bench.results.push(r),
                    Err(e) => {
                        self.bench.error = Some(e);
                        self.bench.queue.clear();
                    }
                }
                return self.bench_next();
            }
            Message::BenchStop => self.bench.queue.clear(),
            Message::Fp16(b) => {
                self.edit(
                    if b {
                        "FP16 allowed. Applies to games started from now on."
                    } else {
                        "FP16 off. Applies to games started from now on."
                    },
                    |c| {
                        c.set_allow_fp16(b);
                        Ok(())
                    },
                );
            }
            Message::LogLevel(l) => {
                self.edit(format!("lsfg-vk log level: {l}"), |c| {
                    c.set_log_level(&l);
                    Ok(())
                });
            }
            Message::DllInput(t) => self.dll_text = t,
            Message::DllSave | Message::DllClear => {
                let v = if matches!(msg, Message::DllClear) { None } else { Some(self.dll_text.clone()) };
                if self.edit("DLL setting saved.", |c| {
                    c.set_dll_override(v.as_deref());
                    Ok(())
                }) && v.is_none()
                {
                    self.dll_text.clear();
                }
            }
            Message::Undo => {
                // This session's backup, or (after a restart) the newest one.
                let Some(b) = self.session_backup.clone().or_else(|| lsfg::backups().into_iter().next()) else { return Task::none() };
                let path = util::lsfg_config_path();
                match std::fs::read_to_string(&b).map_err(anyhow::Error::from).and_then(|t| Config::parse(&path, &t, true)) {
                    // Back up what's there now too, so a restore can itself be undone.
                    Ok(old) => match old.save(true) {
                        Ok(_) => {
                            self.reload_config();
                            self.session_backup = None;
                            let name = b.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            self.toast(
                                format!("Restored the config from {name}. Running games keep their profile until restarted."),
                                ToastKind::Ok,
                            );
                        }
                        Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
                    },
                    Err(e) => self.toast(format!("Couldn't read the backup: {e:#}"), ToastKind::Error),
                }
            }
            Message::Rescan => {
                self.games = steam::scan();
                self.load_covers();
                self.status = steamtimizer_core::detect::detect();
                self.refresh_layers();
                self.reload_config();
                self.with_launcher = steamcfg::games_with_launcher();
                self.launches = diag::all_launches();
                let n = self.games.len();
                self.toast(format!("Found {n} games in {} Steam libraries.", steam::libraries().len()), ToastKind::Info);
            }
            Message::Open(p) => {
                util::open(p.as_os_str());
            }
            Message::Copy(s) => {
                self.toast("Copied. In Steam: right-click the game → Properties → General → Launch options, and paste.", ToastKind::Info);
                return iced::clipboard::write(s);
            }
            Message::CopyMangoHud => return self.copy_mangohud(),
            Message::DismissToast => self.toast = None,
            Message::Tick => return self.tick(),
            Message::Shot(s) => {
                if let Some(path) = self.screenshot.take() {
                    match save_png(&path, &s) {
                        Ok(()) => eprintln!("saved {}", path.display()),
                        Err(e) => eprintln!("screenshot failed: {e:#}"),
                    }
                    return iced::exit();
                }
            }
        }
        Task::none()
    }

    fn tick(&mut self) -> Task<Message> {
        self.ticks += 1;
        if self.screenshot.is_some() {
            if self.ticks == 8
                && let Some(y) = self.scroll
            {
                let to = iced::widget::operation::RelativeOffset { x: None, y: Some(y) };
                return Task::batch([
                    iced::widget::operation::snap_to(super::widgets::SCROLL_ID, to),
                    iced::widget::operation::snap_to(super::widgets::PANEL_SCROLL_ID, to),
                ]);
            }
            if self.ticks == 14 {
                return window::latest().and_then(window::screenshot).map(Message::Shot);
            }
            return Task::none();
        }
        if let Some((_, _, at)) = &self.toast
            && at.elapsed() > Duration::from_secs(7)
        {
            self.toast = None;
        }
        // Pick up edits made elsewhere (lsfg-vk-ui, a text editor), unless a slider is held.
        let path = util::lsfg_config_path();
        if self.draft.is_none() && mtime(&path) != self.cfg_mtime {
            self.reload_config();
        }
        self.refresh_running();
        self.steam_running = steamcfg::steam_running();
        if self.page == Page::Activity || (self.tab == Tab::Status && self.selected.is_some()) {
            self.launches = diag::all_launches();
        }
        Task::none()
    }
}

fn save_png(path: &std::path::Path, s: &window::Screenshot) -> anyhow::Result<()> {
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), s.size.width, s.size.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    w.write_image_data(&s.rgba)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_text_round_trips() {
        let m = parse_env("A=1 B=\"x y\" junk 9X=2 C=");
        assert_eq!(m.get("A").map(String::as_str), Some("1"));
        assert_eq!(m.get("B").map(String::as_str), Some("x y"));
        assert_eq!(m.get("C").map(String::as_str), Some(""));
        assert!(m.contains_key("9X"));
        assert!(!m.contains_key("junk"));
        assert_eq!(parse_env(&render_env(&m)), m);
    }
}
