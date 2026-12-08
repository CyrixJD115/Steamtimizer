//! The game panel's Frame gen tab: the lsfg-vk profile (on/off, pause, presets, multiplier, quality, advanced).

use iced::widget::{button, column, container, row, slider, space, text, toggler};
use iced::{Alignment, Element, Length};

use steamtimizer_core::detect::base_fps;
use steamtimizer_core::lsfg::{MAX_MULT, MIN_FLOW, PRESETS};
use steamtimizer_core::steam::Game;

use super::style::{self, *};
use super::widgets::{btn, hint, section, seg, toggle_row, warn};
use super::{App, Message};

pub fn view<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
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
