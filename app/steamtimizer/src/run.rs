//! `steamtimizer run -- <game command>`: what the launcher calls. It builds the game's command from its launch settings and
//! replaces itself with the game. Anything that goes wrong starts the game unchanged: a launch is never blocked.

use anyhow::{Context, Result};
use std::os::unix::process::CommandExt;
use std::process::Command;

use steamtimizer_core::detect::{self, Status, Tools};
use steamtimizer_core::diag::{self, LaunchRecord};
use steamtimizer_core::launch::{self, Ctx, Hud, Plan};
use steamtimizer_core::lsfg::Config;
use steamtimizer_core::mangohud;
use steamtimizer_core::util;

/// A quick look at the machine: only what the launch needs, so the game starts without delay.
fn status(need_gpus: bool) -> Status {
    Status {
        display: detect::display(),
        gpus: if need_gpus { detect::gpus() } else { Vec::new() },
        tools: Tools {
            gamescope: detect::on_path("gamescope"),
            mangohud: detect::on_path("mangohud"),
            gamemode: detect::on_path("gamemoderun"),
        },
        ..Default::default()
    }
}

fn build(appid: u32, cmd: &[String]) -> Result<Plan> {
    let l = launch::Store::load()?.get(appid);
    let fg = Config::load(&util::lsfg_config_path()).ok().and_then(|c| c.settings_for(appid)).map(|s| s.multiplier);
    // Steam's command for a Proton game runs Proton's script; native games don't.
    let proton = cmd.iter().any(|a| a.contains("/proton") || a.ends_with("proton"));
    let ctx = Ctx::from_status(appid, &status(l.dgpu), fg, proton);
    let mut plan = launch::plan(&l, &ctx, cmd);
    // The overlay reads its config from the file the plan names; write it from the current settings.
    if l.hud != Hud::Off
        && ctx.has_mangohud
        && let Err(e) = mangohud::write_config(&l, &ctx)
    {
        plan.notes.push(format!("MangoHud uses its own settings: {e:#}"));
    }
    Ok(plan)
}

pub fn run(cmd: Vec<String>) -> ! {
    if cmd.is_empty() {
        eprintln!("steamtimizer run: no command. Steam's launch options should read: steamtimizer-launch %command%");
        std::process::exit(2);
    }
    let appid = std::env::var("SteamAppId").ok().and_then(|v| v.parse::<u32>().ok()).filter(|id| *id != 0);
    let (plan, error) = match appid.context("SteamAppId isn't set (not started by Steam?)").and_then(|id| build(id, &cmd)) {
        Ok(p) => (p, None),
        Err(e) => (Plan { argv: cmd.clone(), ..Default::default() }, Some(format!("{e:#}"))),
    };
    if let Some(id) = appid {
        let rec = LaunchRecord { time: 0, env: plan.env.clone(), argv: plan.argv.clone(), notes: plan.notes.clone(), error: error.clone() };
        if let Err(e) = diag::begin_launch(id, rec) {
            eprintln!("steamtimizer: couldn't write the launch record: {e:#}");
        }
    }
    if let Some(e) = &error {
        eprintln!("steamtimizer: starting the game unchanged: {e}");
    }
    for n in &plan.notes {
        eprintln!("steamtimizer: {n}");
    }
    let err = Command::new(&plan.argv[0]).args(&plan.argv[1..]).envs(plan.env.iter().map(|(k, v)| (k, v))).exec();
    // Only reached if the program couldn't start. Fall back to the plain command once.
    eprintln!("steamtimizer: couldn't start {}: {err}", plan.argv[0]);
    if plan.argv != cmd {
        let err = Command::new(&cmd[0]).args(&cmd[1..]).exec();
        eprintln!("steamtimizer: couldn't start {}: {err}", cmd[0]);
    }
    std::process::exit(127)
}
