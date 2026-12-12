//! The game panel's Status tab: what happened at the last start through the launcher, and whether lsfg-vk loaded.

use iced::widget::{column, row, text};
use iced::{Element, Length};

use steamtimizer_core::diag;
use steamtimizer_core::launch::{log_dir, lsfg_log};
use steamtimizer_core::steam::Game;
use steamtimizer_core::util::ago_short;

use super::style::*;
use super::widgets::{btn, card, hint, mono_box, section, warn};
use super::{App, Message, Tab};

/// The open-source engine a launch used, from its recorded variables: (name, switched on).
fn open_engine(rec: &diag::LaunchRecord) -> Option<(&'static str, bool)> {
    let has = |k: &str| rec.env.iter().any(|(ek, v)| ek == k && v == "1");
    if has("OPENFG_ENABLE") {
        Some(("OpenFG", true))
    } else if has("ENABLE_FRAMEFLUX") {
        Some(("FrameFlux", true))
    } else if has("DISABLE_LSFGVK") {
        Some(("", false))
    } else {
        None
    }
}

/// One line verdict on a launch: (text, colour).
pub fn verdict(appid: u32, rec: &diag::LaunchRecord) -> (String, iced::Color) {
    if let Some(e) = &rec.error {
        return (format!("Launcher problem, game started unchanged: {e}"), RED);
    }
    match open_engine(rec) {
        Some((name, true)) => return (format!("Started with {name} switched on"), GREEN),
        Some((_, false)) => return ("Started without frame generation (another engine chosen, switched off)".into(), MUTED),
        None => {}
    }
    match diag::lsfg_report(appid) {
        Some(r) if r.loaded => (
            format!(
                "lsfg-vk loaded \"{}\" ({}), {}",
                r.profile.unwrap_or_default(),
                r.identified_via.unwrap_or_else(|| "?".into()),
                r.multiplier.map(|m| format!("{m}x")).unwrap_or_else(|| "paused".into())
            ),
            GREEN,
        ),
        _ => ("lsfg-vk didn't load".into(), AMBER),
    }
}

pub fn view<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let rec = app.launches.iter().find(|(id, _)| *id == g.appid).map(|(_, r)| r);
    let Some(rec) = rec else {
        let mut c = column![hint(
            "Nothing recorded yet. Status comes from Steamtimizer's launcher: once it's in this game's launch options, every start is \
             recorded here with lsfg-vk's own log, so you can see whether frame generation really loaded."
        )]
        .spacing(10);
        if !app.with_launcher.contains(&g.appid) {
            c = c.push(btn("Set up the launcher", Some(Message::Tab(Tab::Launch)), secondary));
        }
        return c.into();
    };

    let (line, colour) = verdict(g.appid, rec);
    let mut top =
        column![text(format!("Last start: {} ago", ago_short(rec.time))).size(13).color(MUTED), text(line).size(15).color(colour)]
            .spacing(6);
    let report = if open_engine(rec).is_some() { None } else { diag::lsfg_report(g.appid) };
    match &report {
        _ if open_engine(rec).is_some() => {
            top = top.push(hint(
                "OpenFG and FrameFlux don't write a log Steamtimizer reads, so this shows what the launcher switched on. \
             If frames don't look smoother: is the game Vulkan / DXVK / VKD3D, and is the layer installed (Settings)?",
            ))
        }
        Some(r) if r.loaded => {
            if r.reloads > 0 {
                top = top.push(hint(format!("Settings were reloaded live {} time(s) during that session.", r.reloads)));
            }
        }
        _ if app.settings_for(g.appid).is_none() => top = top.push(hint("Frame generation is off for this game, so that's expected.")),
        _ => {
            top = top.push(hint("lsfg-vk writes this log only after it picks a profile. It didn't, so for that launch either:"));
            top = top.push(hint("• frame generation was turned on after the game started (restart it),"));
            top = top.push(hint("• the game draws with OpenGL, not Vulkan (most Proton games are fine),"));
            top = top.push(hint("• or another profile or LSFGVK_* launch option took over."));
        }
    }
    let mut body = column![card("Last launch", top)].spacing(16);

    if let Some(r) = &report
        && !r.problems.is_empty()
    {
        let mut p = column![].spacing(4);
        for m in r.problems.iter().rev().take(8) {
            p = p.push(warn(m.clone()));
        }
        body = body.push(section("LSFG-VK WARNINGS", p));
    }
    if !rec.notes.is_empty() {
        let mut n = column![].spacing(4);
        for m in &rec.notes {
            n = n.push(warn(m.clone()));
        }
        body = body.push(section("LAUNCHER NOTES", n));
    }
    let env: Vec<String> = rec.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
    body = body.push(section(
        "COMMAND",
        column![mono_box(if env.is_empty() { "(no variables)".to_string() } else { env.join("\n") }), mono_box(rec.argv.join(" "))]
            .spacing(6),
    ));
    body = body.push(
        row![
            btn("Open lsfg-vk log", lsfg_log(g.appid).is_file().then(|| Message::Open(lsfg_log(g.appid))), secondary),
            btn("Logs folder", Some(Message::Open(log_dir())), ghost)
        ]
        .spacing(8)
        .width(Length::Fill),
    );
    body.into()
}
