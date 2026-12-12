//! The iced window: state, messages and the shell. `update.rs` changes state; pages and panel tabs live in their own files.

mod activity;
mod bench;
mod games;
mod guide;
mod settings;
pub mod style;
mod tab_fg;
mod tab_launch;
mod tab_status;
mod update;
mod widgets;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use iced::widget::{container, image, row, stack};
use iced::{Alignment, Element, Length, window};

use steamtimizer_core::detect::{self, Status};
use steamtimizer_core::fglayers::{self, Tool};
use steamtimizer_core::launch::{self, Engine, Launch};
use steamtimizer_core::lsfg::{Config, Settings};
use steamtimizer_core::steam::{self, Game};
use steamtimizer_core::{bench as core_bench, steamcfg, util};

#[derive(Default)]
pub struct Options {
    pub screenshot: Option<PathBuf>,
    pub select: Option<String>,
    pub page: Option<String>,
    pub tab: Option<String>,
    /// With --screenshot: scroll the page and panel this far down (0–1) first.
    pub scroll: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Games,
    Bench,
    Activity,
    Guide,
    Settings,
}

impl Page {
    const ALL: [Page; 5] = [Page::Games, Page::Bench, Page::Activity, Page::Guide, Page::Settings];
    fn label(self) -> &'static str {
        match self {
            Page::Games => "Games",
            Page::Bench => "Benchmark",
            Page::Activity => "Activity",
            Page::Guide => "How it works",
            Page::Settings => "Settings",
        }
    }
    fn glyph(self) -> &'static str {
        match self {
            Page::Games => "▦",
            Page::Bench => "◷",
            Page::Activity => "≡",
            Page::Guide => "?",
            Page::Settings => "⚙",
        }
    }
}

/// The selected game's panel tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    FrameGen,
    Launch,
    Status,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    On,
    Off,
    Running,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Recent,
    Name,
    Size,
    FgFirst,
}

impl Sort {
    const ALL: [Sort; 4] = [Sort::Recent, Sort::Name, Sort::Size, Sort::FgFirst];
}

impl std::fmt::Display for Sort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Sort::Recent => "Recently played",
            Sort::Name => "Name",
            Sort::Size => "Size on disk",
            Sort::FgFirst => "Frame gen on first",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    Info,
    Ok,
    Error,
}

/// How a change reaches a game that's already running.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// Multiplier, flow scale, performance mode: lsfg-vk reloads them in the running game.
    Live,
    Enable,
    Disable,
    /// Read only when the game starts.
    NextLaunch,
}

/// One change to the selected game's launch settings.
#[derive(Clone, Debug)]
pub enum LaunchEdit {
    Scaling(bool),
    RenderPct(u32),
    Filter(launch::Filter),
    Sharpness(u32),
    Fit(launch::Fit),
    Fullscreen(bool),
    GrabCursor(bool),
    Vrr(bool),
    Hdr(bool),
    Cap(launch::Cap),
    CapFps(u32),
    Hud(launch::Hud),
    GameMode(bool),
    Dgpu(bool),
    Ntsync(bool),
    Wow64(bool),
    Wayland(bool),
    HudLayout(steamtimizer_core::mangohud::Layout),
    HudPosition(steamtimizer_core::mangohud::Position),
    Env(String),
    Args(String),
    Reset,
}

/// Progress of an OpenFG / FrameFlux install or removal running in the background.
#[derive(Clone, Debug)]
pub enum ToolEvent {
    Step(String),
    /// Ok: what's installed now ("" after a removal).
    Done(Result<String, String>),
}

/// Benchmark resolution choice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Res(pub u32, pub u32);

impl std::fmt::Display for Res {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}×{}", self.0, self.1)
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Nav(Page),
    Search(String),
    Filter(Filter),
    Sort(Sort),
    Select(u32),
    CloseDetail,
    Tab(Tab),
    // Frame generation (lsfg-vk profile)
    Enable(bool),
    Preset(usize),
    Mult(u32),
    Pause(bool),
    /// Sliders moving: shown, saved on release (DraftDone).
    Flow(f32),
    MultDrag(u32),
    DraftDone,
    Perf(bool),
    OverridePresent(bool),
    PreserveSwapchain(bool),
    Split,
    // Frame generation engine (lsfg-vk, OpenFG, FrameFlux) and the open-source layers' settings
    Engine(Engine),
    OpenFgOn(bool),
    OpenFgMult(u32),
    OpenFgPerf(bool),
    ToolInstall(Tool),
    ToolRemove(Tool),
    ToolEvent(Tool, ToolEvent),
    // Launch settings and the launcher
    Launch(LaunchEdit),
    Launcher(bool),
    // Benchmark
    BenchGpu(String),
    BenchRes(Res),
    BenchMult(u32),
    BenchSweep,
    BenchOne,
    BenchDone(Result<core_bench::Result_, String>),
    BenchStop,
    // Settings
    Fp16(bool),
    LogLevel(String),
    DllInput(String),
    DllSave,
    DllClear,
    Undo,
    Rescan,
    Open(PathBuf),
    Copy(String),
    /// Copy the selected game's Steam launch options with MangoHud set up (no launcher needed).
    CopyMangoHud,
    DismissToast,
    Tick,
    Shot(window::Screenshot),
}

#[derive(Default)]
pub struct BenchState {
    pub gpu: Option<String>,
    pub res: Option<Res>,
    pub mult: u32,
    pub queue: Vec<core_bench::Run>,
    pub current: Option<core_bench::Run>,
    pub results: Vec<core_bench::Result_>,
    pub error: Option<String>,
}

pub struct App {
    pub page: Page,
    pub tab: Tab,
    pub status: Status,
    pub games: Vec<Game>,
    /// Steam art per game, with its pixel size (to crop it to each frame's shape).
    pub covers: HashMap<u32, (image::Handle, u32, u32)>,
    pub cfg: Result<Config, String>,
    cfg_mtime: Option<SystemTime>,
    pub store: launch::Store,
    pub store_error: Option<String>,
    pub running: BTreeSet<u32>,
    /// For each running game, the lsfg-vk profile it started with (None: started without frame generation). lsfg-vk picks
    /// the profile once at launch and then only live-reloads multiplier, flow scale and performance mode of that profile.
    pub launched_with: HashMap<u32, Option<String>>,
    /// Games whose Steam launch options include the launcher.
    pub with_launcher: BTreeSet<u32>,
    /// The selected game's launch options per Steam account.
    pub steam_options: Vec<(PathBuf, String)>,
    pub steam_running: bool,
    pub selected: Option<u32>,
    pub search: String,
    pub filter: Filter,
    pub sort: Sort,
    /// The selected game's settings while the flow slider is held (saved on release).
    pub draft: Option<Settings>,
    /// Text being typed into the launch tab's env and args fields (saved as typed).
    pub env_text: String,
    pub args_text: String,
    pub dll_text: String,
    /// The backup taken before this session's first change: Undo restores it.
    pub session_backup: Option<PathBuf>,
    pub bench: BenchState,
    /// OpenFG and FrameFlux: installed or not, and by whom.
    pub layers: Vec<(Tool, fglayers::State)>,
    /// The install or removal running now, with its latest step.
    pub installing: Option<(Tool, String)>,
    pub launches: Vec<(u32, steamtimizer_core::diag::LaunchRecord)>,
    toast: Option<(String, ToastKind, Instant)>,
    screenshot: Option<PathBuf>,
    scroll: Option<f32>,
    ticks: u32,
}

pub fn run(opts: Options) -> iced::Result {
    let fast = opts.screenshot.is_some();
    iced::application(move || App::boot(&opts), App::update, App::view)
        .title(|_: &App| "Steamtimizer".to_string())
        .theme(|_: &App| style::theme())
        .subscription(move |_: &App| {
            iced::time::every(std::time::Duration::from_millis(if fast { 250 } else { 2000 })).map(|_| Message::Tick)
        })
        .window(iced::window::Settings {
            size: iced::Size::new(1360.0, 860.0),
            min_size: Some(iced::Size::new(1040.0, 640.0)),
            icon: iced::window::icon::from_file_data(include_bytes!("../../../../assets/steamtimizer-icon-256.png"), None).ok(),
            ..Default::default()
        })
        .centered()
        .antialiasing(true)
        .run()
}

fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl App {
    fn boot(opts: &Options) -> Self {
        let path = util::lsfg_config_path();
        let games = steam::scan();
        let selected = opts.select.as_deref().and_then(|q| crate::cli::find_game(&games, q).ok()).map(|g| g.appid);
        let page = match opts.page.as_deref() {
            Some("bench") => Page::Bench,
            Some("activity") => Page::Activity,
            Some("guide") => Page::Guide,
            Some("settings") => Page::Settings,
            _ => Page::Games,
        };
        let tab = match opts.tab.as_deref() {
            Some("launch") => Tab::Launch,
            Some("status") => Tab::Status,
            _ => Tab::FrameGen,
        };
        let status = detect::detect();
        // Keep the launcher pointing at this binary (cheap; skipped when unchanged).
        if let Ok(exe) = steamcfg::self_exe()
            && let Err(e) = steamcfg::write_launcher(&exe)
        {
            eprintln!("couldn't write the launcher: {e:#}");
        }
        let (store, store_error) = match launch::Store::load() {
            Ok(s) => (s, None),
            Err(e) => (launch::Store::default(), Some(format!("{e:#}"))),
        };
        let cfg = Config::load(&path).map_err(|e| format!("{e:#}"));
        let mut app = App {
            page,
            tab,
            bench: BenchState {
                gpu: status.discrete_gpu().or(status.gpus.first()).map(|g| g.name.clone()),
                res: status.display.map(|d| Res(d.width, d.height)),
                mult: 2,
                ..Default::default()
            },
            dll_text: cfg.as_ref().ok().and_then(|c| c.dll_override()).unwrap_or_default(),
            status,
            covers: HashMap::new(),
            games,
            cfg_mtime: mtime(&path),
            cfg,
            store,
            store_error,
            running: BTreeSet::new(),
            launched_with: HashMap::new(),
            with_launcher: steamcfg::games_with_launcher(),
            steam_options: Vec::new(),
            steam_running: steamcfg::steam_running(),
            selected: None,
            search: String::new(),
            filter: Filter::All,
            sort: Sort::Recent,
            draft: None,
            env_text: String::new(),
            args_text: String::new(),
            session_backup: None,
            layers: Vec::new(),
            installing: None,
            launches: steamtimizer_core::diag::all_launches(),
            toast: None,
            screenshot: opts.screenshot.clone(),
            scroll: opts.scroll,
            ticks: 0,
        };
        app.load_covers();
        app.refresh_layers();
        app.refresh_running();
        if let Some(id) = selected {
            app.select(id);
        }
        app
    }

    fn load_covers(&mut self) {
        self.covers = self
            .games
            .iter()
            .filter_map(|g| {
                let p = g.cover.as_ref()?;
                let (w, h) = ::image::image_dimensions(p).ok()?;
                Some((g.appid, (image::Handle::from_path(p), w, h)))
            })
            .collect();
    }

    pub fn game(&self, appid: u32) -> Option<&Game> {
        self.games.iter().find(|g| g.appid == appid)
    }

    pub fn settings_for(&self, appid: u32) -> Option<Settings> {
        self.cfg.as_ref().ok().and_then(|c| c.settings_for(appid))
    }

    /// The selected game's settings as shown (the slider draft wins while held).
    pub fn shown_settings(&self, appid: u32) -> Option<Settings> {
        match (self.selected == Some(appid), self.draft) {
            (true, Some(d)) => Some(d),
            _ => self.settings_for(appid),
        }
    }

    pub fn launch_for(&self, appid: u32) -> Launch {
        self.store.get(appid)
    }

    pub fn profile_name(&self, appid: u32) -> Option<String> {
        let c = self.cfg.as_ref().ok()?;
        c.profile_for(appid).map(|i| c.profiles[i].name.clone())
    }

    pub fn enabled_count(&self) -> usize {
        self.games.iter().filter(|g| self.fg_on(g.appid)).count()
    }

    /// Frame generation is on for this game, with whichever engine it uses.
    pub fn fg_on(&self, appid: u32) -> bool {
        let l = self.launch_for(appid);
        match l.engine {
            Engine::Lsfg => self.settings_for(appid).is_some(),
            _ => l.open_fg.enabled,
        }
    }

    pub fn layer_state(&self, t: Tool) -> fglayers::State {
        self.layers.iter().find(|(x, _)| *x == t).map(|(_, s)| s.clone()).unwrap_or(fglayers::State::Missing)
    }

    pub(super) fn refresh_layers(&mut self) {
        self.layers = Tool::ALL.into_iter().map(|t| (t, fglayers::state(t))).collect();
    }

    /// The launch context for a game, as the launcher would build it now.
    pub fn launch_ctx(&self, g: &Game) -> launch::Ctx {
        let l = self.launch_for(g.appid);
        let fg = l.fg_multiplier(self.settings_for(g.appid).map(|s| s.multiplier));
        let mut c = launch::Ctx::from_status(g.appid, &self.status, fg, g.proton);
        c.missing_engine = l.open_fg_on() && l.engine.tool().is_some_and(|t| !self.layer_state(t).installed());
        c
    }

    /// Track running games, and remember the profile each one started with.
    fn refresh_running(&mut self) {
        self.running = steam::running_appids();
        self.launched_with.retain(|id, _| self.running.contains(id));
        for id in self.running.clone() {
            if !self.launched_with.contains_key(&id) {
                let p = self.profile_name(id);
                self.launched_with.insert(id, p);
            }
        }
    }

    /// What a change means for the game if it's running right now (empty when it isn't).
    pub fn live_note(&self, appid: u32, change: Change) -> &'static str {
        let Some(started) = self.launched_with.get(&appid) else { return "" };
        let same_profile = started.is_some() && *started == self.profile_name(appid);
        match change {
            Change::Live if same_profile => " Applied live.",
            Change::Live | Change::Enable if started.is_none() => " Restart the game to turn it on.",
            Change::Live => " Restart the game to use it (it started with another profile).",
            Change::Enable => "",
            Change::Disable => " The running game keeps it until you restart it.",
            Change::NextLaunch => " Takes effect next time the game starts.",
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.page {
            Page::Games => games::view(self),
            Page::Bench => bench::view(self),
            Page::Activity => activity::view(self),
            Page::Guide => guide::view(self),
            Page::Settings => settings::view(self),
        };
        let main = row![widgets::sidebar(self), container(body).width(Length::Fill).height(Length::Fill)];
        let mut layers: Vec<Element<'_, Message>> = vec![main.into()];
        if let Some((msg, kind, _)) = &self.toast {
            // Bottom-left of the content, clear of the game panel on the right.
            layers.push(
                container(widgets::toast(msg, *kind))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Start)
                    .align_y(Alignment::End)
                    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 22.0, left: 254.0 })
                    .into(),
            );
        }
        stack(layers).into()
    }
}
