//! The game panel's Frame gen tab: the engine (lsfg-vk, OpenFG or FrameFlux), then for lsfg-vk its profile (on/off, pause,
//! presets, multiplier, quality, advanced), and for OpenFG / FrameFlux their launcher settings and a one-click install.

use iced::widget::{button, column, container, row, slider, space, text, toggler};
use iced::{Alignment, Element, Length};

use steamtimizer_core::detect::base_fps;
use steamtimizer_core::fglayers::{State, Tool};
use steamtimizer_core::launch::Engine;
use steamtimizer_core::lsfg::{MAX_MULT, MIN_FLOW, PRESETS};
use steamtimizer_core::steam::Game;

use super::style::{self, *};
use super::widgets::{btn, hint, section, seg, toggle_row, warn};
use super::{App, Message, Tab};

pub fn view<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let l = app.launch_for(g.appid);
    let engines: Vec<(Engine, String)> = Engine::ALL
        .into_iter()
        .map(|e| {
            let missing = e.tool().is_some_and(|t| !app.layer_state(t).installed());
            (e, if missing { format!("{e} ↓") } else { e.to_string() })
        })
        .collect();
    let blurb = match l.engine {
        Engine::Lsfg => "Lossless Scaling's frame generation (needs your copy of Lossless Scaling). Works without the launcher.",
        Engine::OpenFg => "Open source (MIT), AMD FidelityFX optical flow, 2x–4x. Free; switched on by the launcher.",
        Engine::FrameFlux => "Open source (LGPL-2.1), 2x–6x. Free; switched on by the launcher.",
    };
    let pick = section("ENGINE", column![seg(&engines, l.engine, Message::Engine), hint(blurb)].spacing(8));
    let rest = match l.engine {
        Engine::Lsfg => lsfg_view(app, g),
        e => open_view(app, g, e),
    };
    column![pick, rest].spacing(16).into()
}

/// Install / progress card for an open-source layer that isn't installed yet.
pub fn install_card<'a>(app: &'a App, t: Tool) -> Element<'a, Message> {
    let mut c = column![text(format!("{t} isn't installed")).size(15).font(BOLD), hint(t.how()),].spacing(8);
    match &app.installing {
        Some((x, step)) if *x == t => c = c.push(text(format!("⏳ {step}")).size(13).color(ACCENT)),
        busy => {
            c = c.push(
                row![
                    btn(format!("Install {t}"), busy.is_none().then_some(Message::ToolInstall(t)), primary),
                    btn("Project page", Some(Message::Open(t.url().into())), ghost),
                ]
                .spacing(8),
            );
        }
    }
    if t == Tool::OpenFg {
        let missing = steamtimizer_core::fglayers::build_tools_missing();
        if !missing.is_empty() {
            c = c.push(warn(format!(
                "Missing build tools: {}. Install them first: {}",
                missing.join(", "),
                steamtimizer_core::fglayers::build_tools_hint()
            )));
        }
    }
    container(c).padding(14).width(Length::Fill).style(style::card).into()
}

fn open_view<'a>(app: &'a App, g: &'a Game, e: Engine) -> Element<'a, Message> {
    let l = app.launch_for(g.appid);
    let f = l.open_fg;
    let t = e.tool().expect("open-source engine");
    let installed = app.layer_state(t).installed();
    let mut body = column![].spacing(16);
    if !installed {
        body = body.push(install_card(app, t));
    } else if let State::External(_) = app.layer_state(t) {
        body = body.push(hint(format!("{t} is installed outside Steamtimizer (a package or its own script); it's used as is.")));
    }

    let toggle = container(
        row![
            column![
                text("Frame generation").size(16).font(BOLD),
                text(if f.enabled {
                    format!("On: the launcher switches {e} on when this game starts.")
                } else {
                    format!("Off: {e} leaves this game alone.")
                })
                .size(12)
                .color(MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            toggler(f.enabled).on_toggle(Message::OpenFgOn).size(24),
        ]
        .align_y(Alignment::Center),
    )
    .padding(14)
    .style(if f.enabled { card_hi } else { style::card });
    body = body.push(toggle);

    if !app.with_launcher.contains(&g.appid) {
        body = body.push(
            column![
                warn(format!("{e} is switched on by Steamtimizer's launcher, which isn't in this game's Steam launch options yet.")),
                row![btn("Set up the launcher", Some(Message::Tab(Tab::Launch)), amber)],
            ]
            .spacing(8),
        );
    }
    if app.running.contains(&g.appid) {
        body = body.push(warn("The game is running: changes here take effect the next time it starts."));
    }

    let quick: Vec<(u32, String)> = (2..=e.max_mult()).map(|m| (m, format!("{m}x"))).collect();
    let mut mult = column![seg(&quick, f.multiplier.clamp(2, e.max_mult()), Message::OpenFgMult)].spacing(8);
    mult = mult.push(hint(match app.status.refresh() {
        Some(hz) => format!(
            "{}x: {} frame(s) generated for each real one. On your {hz} Hz screen the game should hold {} fps (the Scaling & launch tab's auto cap does that). {e} is told your refresh rate and shows no more than that.",
            f.multiplier,
            f.multiplier - 1,
            base_fps(hz, f.multiplier)
        ),
        None => format!("{}x: {} frame(s) generated for each real one.", f.multiplier, f.multiplier - 1),
    }));
    body = body.push(section("MULTIPLIER", mult));
    body = body.push(section(
        "QUALITY",
        toggle_row(
            "Performance mode",
            match e {
                Engine::OpenFg => "Half-resolution motion search: about twice as fast, softer edges.",
                _ => "FrameFlux's \"performance\" profile instead of \"quality\": cheaper, rougher.",
            },
            f.performance,
            Message::OpenFgPerf,
        ),
    ));
    body = body.push(section(
        "GOOD TO KNOW",
        column![
            hint(match e {
                Engine::OpenFg => "A preview release, tested on AMD RDNA3 cards; NVIDIA and Intel are expected to work but unconfirmed.",
                _ => "Experimental, with no published test results. On first start it writes a frameflux.ini into the game's folder.",
            }),
            hint("lsfg-vk is kept out of this game while another engine is chosen, so frames are never generated twice."),
            hint("Online games with anti-cheat: a layer runs inside the game. Try single player first."),
        ]
        .spacing(6),
    ));
    body.into()
}

fn lsfg_view<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let shown = app.shown_settings(g.appid);
    let on = shown.is_some();
    let paused = shown.is_some_and(|s| s.paused());

    let toggle = container(
        row![
            column![
                text("Frame generation").size(16).font(BOLD),
                text(match (on, paused) {
                    (false, _) => "Off: lsfg-vk leaves this game alone.",
                    (true, true) => "Paused: lsfg-vk is loaded but adds no frames.",
                    (true, false) => "On: lsfg-vk adds frames when this game starts.",
                })
                .size(12)
                .color(MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            toggler(on).on_toggle(Message::Enable).size(24),
        ]
        .align_y(Alignment::Center),
    )
    .padding(14)
    .style(if on { card_hi } else { style::card });

    let mut body = column![toggle].spacing(16);

    if app.running.contains(&g.appid) {
        let note = match app.launched_with.get(&g.appid) {
            Some(Some(p)) if app.profile_name(g.appid).as_ref() == Some(p) => {
                "Running with frame generation: multiplier, pause, flow scale and performance mode apply live. The advanced options wait for the next launch."
            }
            Some(Some(_)) if on => "Running with frame generation from another profile: restart the game to use these settings.",
            Some(Some(_)) => "Running with frame generation: it stays on until you restart the game.",
            _ if on => "Running without frame generation: restart the game to turn it on.",
            _ => "Running without frame generation.",
        };
        body = body.push(warn(note));
    }

    if on {
        body = body.push(toggle_row(
            "Pause",
            "Keeps lsfg-vk loaded but adds no frames (1x). Applies live, so you can compare in-game.",
            paused,
            Message::Pause,
        ));
    }

    // Presets (also turn it on when off).
    let mut tiles = column![].spacing(8);
    for (pi, pair) in PRESETS.chunks(2).enumerate() {
        let mut r = row![].spacing(8);
        for (j, p) in pair.iter().enumerate() {
            let sel = shown.is_some_and(|s| s == p.settings);
            let t = column![text(p.name).size(14).font(BOLD).color(if sel { ACCENT } else { TEXT }), text(p.blurb).size(11).color(MUTED)]
                .spacing(2);
            r = r.push(button(t).width(Length::Fill).padding([10, 12]).style(style::tile(sel)).on_press(Message::Preset(pi * 2 + j)));
        }
        tiles = tiles.push(r);
    }
    body = body.push(section(if on { "PRESETS" } else { "OR START FROM A PRESET" }, tiles));

    let Some(s) = shown else { return body.into() };
    if paused {
        body = body.push(hint("Un-pause to change the multiplier."));
    } else {
        let quick: Vec<(u32, String)> = [2, 3, 4, 5, 6, 8].iter().map(|m| (*m, format!("{m}x"))).collect();
        let mut mult = column![seg(&quick, s.multiplier, Message::Mult)].spacing(8);
        mult = mult.push(
            row![
                text("More").size(12).color(MUTED),
                slider(2.0..=MAX_MULT as f64, s.multiplier as f64, |v| Message::MultDrag(v.round() as u32))
                    .step(1.0)
                    .on_release(Message::DraftDone),
                text(format!("{}x", s.multiplier)).size(13).font(BOLD).color(ACCENT).width(36),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
        let explain = match app.status.refresh() {
            Some(hz) => format!(
                "{}x: {} frame(s) generated for each real one. On your {hz} Hz screen the game should hold {} fps; set that cap in the Scaling & launch tab or in the game.",
                s.multiplier,
                s.multiplier - 1,
                base_fps(hz, s.multiplier)
            ),
            None => format!("{}x: {} frame(s) generated for each real one.", s.multiplier, s.multiplier - 1),
        };
        mult = mult.push(hint(explain));
        if s.multiplier > 4 {
            mult = mult.push(warn("Above 4x, artifacts grow quickly. High multipliers suit 240 Hz+ screens with a low base frame rate."));
        }
        body = body.push(section("MULTIPLIER", mult));
    }

    let flow = column![
        row![
            text("Flow scale").size(14),
            space::horizontal(),
            text(format!("{:.0}%", s.flow_scale * 100.0)).size(14).font(BOLD).color(ACCENT)
        ],
        slider(MIN_FLOW..=1.0, s.flow_scale, Message::Flow).step(0.05_f32).on_release(Message::DraftDone),
        hint("How finely motion is tracked. Lower is faster; 50–75% is barely visible at 1440p and up."),
    ]
    .spacing(8);
    body = body.push(section(
        "QUALITY",
        column![
            flow,
            toggle_row("Performance mode", "A lighter model: much cheaper, a little rougher.", s.performance_mode, Message::Perf)
        ]
        .spacing(14),
    ));

    body = body.push(section(
        "ADVANCED (NEXT LAUNCH)",
        column![
            toggle_row(
                "Force V-Sync (FIFO)",
                "lsfg-vk paces frames with V-Sync. Leave on.",
                s.override_present_mode,
                Message::OverridePresent
            ),
            toggle_row(
                "Keep swapchain image count",
                "Only if this game crashes or freezes with frame gen on; may stutter otherwise.",
                s.preserve_swapchain_image_count,
                Message::PreserveSwapchain
            ),
        ]
        .spacing(12),
    ));

    if let Ok(cfg) = &app.cfg
        && let Some(i) = cfg.profile_for(g.appid)
    {
        let p = &cfg.profiles[i];
        let others = p.active_in.len().saturating_sub(1);
        let mut info = column![hint(format!("lsfg-vk profile \"{}\", matched by App ID {}.", p.name, g.appid))].spacing(8);
        if others > 0 {
            info = info.push(warn(format!("Shared with {others} other game(s)/app(s); changes here affect them too.")));
            info = info.push(btn("Give this game its own profile", Some(Message::Split), amber));
        }
        body = body.push(section("PROFILE", info));
    }
    body.into()
}
