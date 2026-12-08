//! The command line: everything the window does, for scripts and terminals.

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

use steamtimizer_core::lsfg::{self, Config, PRESETS, Settings};
use steamtimizer_core::steam::{self, Game};
use steamtimizer_core::{bench, detect, diag, launch, mangohud, steamcfg, util};

#[derive(Parser)]
#[command(
    name = "steamtimizer",
    version,
    about = "One-click lsfg-vk frame generation for your Steam games. Run with no command for the window."
)]
pub struct Cli {
    /// Use this lsfg-vk config file instead of ~/.config/lsfg-vk/conf.toml.
    #[arg(long, global = true)]
    pub config: Option<PathBuf>,
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Open the window (the default).
    Gui {
        /// Save a PNG of the window after it settles, then quit.
        #[arg(long)]
        screenshot: Option<PathBuf>,
        /// Open with this game selected (App ID or name).
        #[arg(long)]
        select: Option<String>,
        /// Open this page: games, bench, activity, guide or settings.
        #[arg(long)]
        page: Option<String>,
        /// Open the selected game's panel on this tab: fg, launch or status.
        #[arg(long)]
        tab: Option<String>,
        /// With --screenshot: scroll the page and the game panel this far down first (0 to 1).
        #[arg(long, requires = "screenshot")]
        scroll: Option<f32>,
    },
    /// Start a game with its Steamtimizer launch settings (Steam calls this through steamtimizer-launch).
    Run {
        /// The game command (Steam's %command%).
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
        cmd: Vec<String>,
    },
    /// Show, add or remove the Steamtimizer launcher in a game's Steam launch options (adding/removing needs Steam closed).
    Launcher {
        /// App ID or (part of) the game's name.
        game: String,
        /// show, on or off.
        #[arg(default_value = "show")]
        action: String,
    },
    /// Set a game's MangoHud overlay and print its Steam launch options (works without the launcher).
    Mangohud {
        /// App ID or (part of) the game's name.
        game: String,
        /// off, game (the game's own frames) or all (generated frames included). Default: keep the game's setting, or all.
        #[arg(long)]
        mode: Option<String>,
        /// minimal, standard or full.
        #[arg(long)]
        layout: Option<String>,
        /// top-left, top-right, bottom-left or bottom-right.
        #[arg(long)]
        position: Option<String>,
    },
    /// Benchmark lsfg-vk on a GPU (no game needed).
    Bench {
        /// GPU name as Vulkan reports it (default: the discrete GPU).
        #[arg(long)]
        gpu: Option<String>,
        /// Resolution, e.g. 2560x1440 (default: your display).
        #[arg(long)]
        res: Option<String>,
        #[arg(long, default_value_t = 2)]
        mult: u32,
        #[arg(long, default_value_t = 1.0)]
        flow: f32,
        #[arg(long)]
        perf: bool,
        #[arg(long, default_value_t = 5)]
        secs: u32,
    },
    /// What happened at a game's last launch through Steamtimizer: the command, and whether lsfg-vk loaded.
    Log {
        /// App ID or (part of) the game's name.
        game: String,
    },
    /// Show what's installed and where the config is.
    Status,
    /// List your installed Steam games and their frame generation.
    List,
    /// Turn frame generation on for a game, or change its settings.
    On {
        /// App ID or (part of) the game's name.
        game: String,
        /// Quality, Balanced, Smooth or "Max FPS".
        #[arg(long)]
        preset: Option<String>,
        /// Frames shown per rendered frame, 2-20 (1 pauses frame generation, live).
        #[arg(long)]
        mult: Option<u32>,
        /// Motion-estimate resolution, 0.25-1.0.
        #[arg(long)]
        flow: Option<f32>,
        /// Use the lighter model (true/false).
        #[arg(long)]
        perf: Option<bool>,
    },
    /// Turn frame generation off for a game.
    Off {
        /// App ID or (part of) the game's name.
        game: String,
    },
}

/// Find one game by App ID or by a case-insensitive part of its name.
pub fn find_game<'a>(games: &'a [Game], q: &str) -> Result<&'a Game> {
    if let Ok(id) = q.parse::<u32>()
        && let Some(g) = games.iter().find(|g| g.appid == id)
    {
        return Ok(g);
    }
    let ql = q.to_lowercase();
    if let Some(g) = games.iter().find(|g| g.name.to_lowercase() == ql) {
        return Ok(g);
    }
    let hits: Vec<&Game> = games.iter().filter(|g| g.name.to_lowercase().contains(&ql)).collect();
    match hits.as_slice() {
        [g] => Ok(g),
        [] => bail!("no installed game matches \"{q}\" (try `steamtimizer list`)"),
        many => bail!(
            "\"{q}\" matches {} games: {}. Use the App ID.",
            many.len(),
            many.iter().map(|g| format!("{} ({})", g.name, g.appid)).collect::<Vec<_>>().join(", ")
        ),
    }
}

pub fn run(cmd: Cmd) -> Result<()> {
    let path = util::lsfg_config_path();
    match cmd {
        Cmd::Gui { .. } | Cmd::Run { .. } => unreachable!("handled in main"),
        Cmd::Status => {
            let s = detect::detect();
            let yes = |b: bool| if b { "yes" } else { "NO" };
            println!("lsfg-vk layer:     {}{}", yes(s.layer), s.version.as_deref().map(|v| format!(" ({v})")).unwrap_or_default());
            println!("lsfg-vk-cli:       {}", yes(s.cli));
            println!("Lossless Scaling:  {}", s.dll.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "NOT FOUND".into()));
            println!("LS branch:         {}", s.ls_branch.as_deref().unwrap_or("unknown"));
            println!(
                "Display:           {}",
                s.display.map(|d| format!("{}x{} @ {} Hz", d.width, d.height, d.refresh)).unwrap_or_else(|| "unknown".into())
            );
            for g in &s.gpus {
                println!("GPU:               {}{}", g.name, if g.discrete { " (discrete)" } else { " (integrated)" });
            }
            let t = &s.tools;
            println!("gamescope / MangoHud / GameMode: {} / {} / {}", yes(t.gamescope), yes(t.mangohud), yes(t.gamemode));
            println!("Launcher:          {}", steamcfg::launcher_path().display());
            println!("Config:            {}", path.display());
            println!("Steam libraries:   {}", steam::libraries().iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
            if let Some(p) = s.problem() {
                println!("\n{p}");
            }
        }
        Cmd::List => {
            let cfg = Config::load(&path)?;
            let running = steam::running_appids();
            for g in steam::scan() {
                let fg = match cfg.profile_for(g.appid) {
                    Some(i) => format!("ON  {}  [{}]", cfg.profiles[i].settings.summary(), cfg.profiles[i].name),
                    None => "off".into(),
                };
                let run = if running.contains(&g.appid) { "  (running)" } else { "" };
                let name: String =
                    if g.name.chars().count() > 44 { g.name.chars().take(43).chain(['…']).collect() } else { g.name.clone() };
                println!("{:>8}  {name:<44}  {fg}{run}", g.appid);
            }
        }
        Cmd::On { game, preset, mult, flow, perf } => {
            let games = steam::scan();
            let g = find_game(&games, &game)?;
            let mut cfg = Config::load(&path)?;
            let mut s: Settings = cfg.settings_for(g.appid).unwrap_or(PRESETS[0].settings);
            if let Some(p) = preset {
                let Some(p) = PRESETS.iter().find(|x| x.name.eq_ignore_ascii_case(&p)) else {
                    bail!("unknown preset \"{p}\"; one of: {}", PRESETS.iter().map(|p| p.name).collect::<Vec<_>>().join(", "))
                };
                s = p.settings;
            }
            if let Some(m) = mult {
                if !(1..=lsfg::MAX_MULT).contains(&m) {
                    bail!("--mult must be 1-{} (1 pauses frame generation)", lsfg::MAX_MULT);
                }
                s.multiplier = m;
            }
            if let Some(f) = flow {
                if !(lsfg::MIN_FLOW..=1.0).contains(&f) {
                    bail!("--flow must be 0.25-1.0");
                }
                s.flow_scale = f;
            }
            if let Some(p) = perf {
                s.performance_mode = p;
            }
            cfg.set_game(g.appid, &g.name, &s)?;
            let r = cfg.save(true)?;
            println!("{}: frame generation ON, {}", g.name, s.summary());
            report(&r);
        }
        Cmd::Off { game } => {
            let games = steam::scan();
            let g = find_game(&games, &game)?;
            let mut cfg = Config::load(&path)?;
            if cfg.profile_for(g.appid).is_none() {
                println!("{}: frame generation was already off", g.name);
                return Ok(());
            }
            cfg.disable_game(g.appid)?;
            let r = cfg.save(true)?;
            println!("{}: frame generation OFF", g.name);
            report(&r);
        }
        Cmd::Mangohud { game, mode, layout, position } => {
            let games = steam::scan();
            let g = find_game(&games, &game)?;
            let mut store = launch::Store::load()?;
            let mut l = store.get(g.appid);
            if let Some(m) = mode {
                l.hud = match m.as_str() {
                    "off" => launch::Hud::Off,
                    "game" => launch::Hud::On,
                    "all" => launch::Hud::Output,
                    _ => bail!("--mode must be off, game or all"),
                };
            } else if l.hud == launch::Hud::Off {
                l.hud = launch::Hud::Output;
            }
            if let Some(x) = layout {
                l.hud_layout = mangohud::Layout::ALL
                    .into_iter()
                    .find(|v| v.label().eq_ignore_ascii_case(&x))
                    .ok_or_else(|| anyhow::anyhow!("--layout must be minimal, standard or full"))?;
            }
            if let Some(x) = position {
                l.hud_position = mangohud::Position::ALL
                    .into_iter()
                    .find(|v| v.arg() == x)
                    .ok_or_else(|| anyhow::anyhow!("--position must be top-left, top-right, bottom-left or bottom-right"))?;
            }
            store.set(g.appid, l.clone());
            store.save()?;
            let fg = Config::load(&util::lsfg_config_path()).ok().and_then(|c| c.settings_for(g.appid)).map(|s| s.multiplier);
            let ctx = launch::Ctx::from_status(g.appid, &detect::detect(), fg, g.proton);
            if l.hud == launch::Hud::Off {
                println!("{}: MangoHud overlay off. Remove the MangoHud part from its Steam launch options.", g.name);
                return Ok(());
            }
            let path = mangohud::write_config(&l, &ctx)?;
            let current = steamcfg::launch_options(g.appid).first().map(|x| x.1.clone()).unwrap_or_default();
            println!("{}: MangoHud config {}", g.name, path.display());
            println!("Steam launch options (Properties → General → Launch options):\n{}", mangohud::steam_line(&l, &ctx, &current));
        }
        Cmd::Launcher { game, action } => {
            let games = steam::scan();
            let g = find_game(&games, &game)?;
            // The line we print or write names the launcher script, so make sure it exists and points here.
            steamcfg::write_launcher(&std::env::current_exe()?)?;
            match action.as_str() {
                "show" => {
                    let opts = steamcfg::launch_options(g.appid);
                    if opts.is_empty() {
                        println!("{}: Steam has no settings entry for it yet (start it once from Steam).", g.name);
                    }
                    for (p, o) in opts {
                        let has = steamcfg::LaunchLine::parse(&o).has_launcher();
                        println!(
                            "{}  launcher: {}  options: {}",
                            p.display(),
                            if has { "yes" } else { "no" },
                            if o.is_empty() { "(none)" } else { &o }
                        );
                    }
                    println!(
                        "line with the launcher: {}",
                        steamcfg::line_with_launcher(&steamcfg::launch_options(g.appid).first().map(|x| x.1.clone()).unwrap_or_default())
                    );
                }
                "on" | "off" => {
                    let n = steamcfg::set_launcher(g.appid, action == "on")?;
                    println!("{}: launcher {} in {n} Steam account(s)", g.name, if action == "on" { "added" } else { "removed" });
                }
                _ => bail!("action must be show, on or off"),
            }
        }
        Cmd::Bench { gpu, res, mult, flow, perf, secs } => {
            let s = detect::detect();
            let (width, height) = match res {
                Some(r) => {
                    let (w, h) = r.split_once('x').ok_or_else(|| anyhow::anyhow!("--res must look like 1920x1080"))?;
                    (w.parse()?, h.parse()?)
                }
                None => s.display.map(|d| (d.width, d.height)).unwrap_or((1920, 1080)),
            };
            let gpu = gpu.or_else(|| s.discrete_gpu().map(|g| g.name.clone()));
            println!(
                "Benchmarking {width}x{height}, {mult}x, flow {flow:.2}{} on {} for {secs} s…",
                if perf { ", performance mode" } else { "" },
                gpu.as_deref().unwrap_or("the default GPU")
            );
            let r =
                bench::run(bench::Run { gpu, width, height, multiplier: mult, flow_scale: flow, performance_mode: perf, seconds: secs })?;
            println!("lsfg-vk can take {:.0} fps from the game and show {:.0} fps.", r.base_fps, r.output_fps);
        }
        Cmd::Log { game } => {
            let games = steam::scan();
            let g = find_game(&games, &game)?;
            let Some(rec) = diag::last_launch(g.appid) else {
                println!("{}: no launch through Steamtimizer recorded yet.", g.name);
                return Ok(());
            };
            println!("{}: last launch {} ago", g.name, util::ago_short(rec.time));
            if let Some(e) = &rec.error {
                println!("launcher error (game started unchanged): {e}");
            }
            for (k, v) in &rec.env {
                println!("  env  {k}={v}");
            }
            println!("  cmd  {}", rec.argv.join(" "));
            for n in &rec.notes {
                println!("  note {n}");
            }
            match diag::lsfg_report(g.appid) {
                Some(r) if r.loaded => println!(
                    "lsfg-vk loaded profile '{}' ({}), now {}",
                    r.profile.unwrap_or_default(),
                    r.identified_via.unwrap_or_default(),
                    r.multiplier.map(|m| format!("{m}x")).unwrap_or_else(|| "paused".into())
                ),
                _ => println!("lsfg-vk did not load for that launch (no profile matched, or the game isn't Vulkan)."),
            }
        }
    }
    Ok(())
}

fn report(r: &lsfg::SaveReport) {
    if let Some(b) = &r.backed_up {
        println!("backup: {}", b.display());
    }
    if !r.checked {
        println!("note: lsfg-vk-cli wasn't found, so the config wasn't validated");
    }
}
