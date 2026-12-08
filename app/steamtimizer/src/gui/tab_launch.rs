//! The game panel's Scaling & launch tab: the launcher, and the per-game launch settings it applies (frame cap, gamescope
//! scaling, HDR, overlay, GPU, Proton options, custom variables), with a preview of the command it will run.

use iced::widget::{column, container, pick_list, row, slider, space, text, text_input};
use iced::{Alignment, Element, Length};

use steamtimizer_core::detect::base_fps;
use steamtimizer_core::launch::{self, Cap, Fit, Hud, Launch, RENDER_STEPS};
use steamtimizer_core::mangohud::{self, Layout, Position};
use steamtimizer_core::steam::Game;
use steamtimizer_core::steamcfg;

use super::style::{self, *};
use super::widgets::{btn, card, hint, mono_box, section, seg, toggle_row, warn};
use super::{App, LaunchEdit as E, Message};

fn launcher_card<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let has = app.with_launcher.contains(&g.appid);
    let current = app.steam_options.first().map(|x| x.1.clone()).unwrap_or_default();
    let line = steamcfg::line_with_launcher(&current);
    let mut c = column![].spacing(10);
    if has {
        c = c.push(text("✓ In this game's Steam launch options. The settings below apply at every start.").size(13).color(GREEN));
    } else {
        c = c.push(hint(
            "These settings are applied by Steamtimizer's launcher, which goes in the game's Steam launch options once. \
             It never stops a game from starting: if Steamtimizer is removed, the game simply starts unchanged.",
        ));
    }
    let can_write = !app.steam_running && !app.steam_options.is_empty();
    let mut buttons = row![].spacing(8);
    if has {
        buttons = buttons.push(btn("Remove from Steam", can_write.then_some(Message::Launcher(false)), danger));
    } else {
        buttons = buttons.push(btn("Add to Steam", can_write.then_some(Message::Launcher(true)), primary));
        buttons = buttons.push(btn("Copy line", Some(Message::Copy(line.clone())), secondary));
    }
    c = c.push(buttons);
    if !has {
        if app.steam_running {
            c = c.push(warn("Steam is open, so it can't be added for you (Steam would overwrite it). Close Steam, or copy the line into Properties → General → Launch options:"));
        } else if app.steam_options.is_empty() {
            c = c.push(warn("Steam has no settings entry for this game yet: start it once from Steam, or copy the line:"));
        }
        c = c.push(mono_box(line));
    }
    if !current.is_empty() && current != steamcfg::line_with_launcher("") {
        c = c.push(hint(format!("Current launch options: {current}")));
        if current.contains("mangohud") || current.contains("MANGOHUD") {
            c = c.push(warn(
                "They already start MangoHud (above lsfg-vk, so it counts only real frames). Use the MangoHud overlay below instead: \
                 its launch options replace that setup.",
            ));
        }
    }
    card("Launcher", c)
}

fn overlay<'a>(app: &'a App, g: &'a Game, l: &Launch, ctx: &launch::Ctx) -> Element<'a, Message> {
    let huds = [(Hud::Off, "Off".to_string()), (Hud::On, "Game fps".to_string()), (Hud::Output, "All frames".to_string())];
    let mut ov = column![seg(&huds, l.hud, |h| Message::Launch(E::Hud(h)))].spacing(10);
    let fg = ctx.fg_multiplier.filter(|m| *m > 1);
    let hz = app.status.refresh();
    ov = ov.push(hint(match (l.hud, fg) {
        (Hud::Off, _) => "Off. Game fps shows the frames the game renders; All frames also counts lsfg-vk's generated ones.".to_string(),
        (Hud::On, Some(m)) => format!(
            "Counts only the frames the game renders: about {} fps is ideal at {m}x. You see {m}× that on screen.",
            hz.map_or("refresh ÷ multiplier".to_string(), |hz| base_fps(hz, m).to_string())
        ),
        (Hud::On, None) => "The game's frame rate.".to_string(),
        (Hud::Output, Some(m)) => format!(
            "Counts every frame shown, generated ones included (marked FG): up to {} fps at {m}x. Real frames = shown ÷ {m}. \
             MangoHud is loaded below lsfg-vk to see them.",
            hz.map_or("your refresh rate".to_string(), |hz| hz.to_string())
        ),
        (Hud::Output, None) => {
            "Counts every frame shown. Frame generation is off for this game, so that's the game's own rate.".to_string()
        }
    }));
    if l.hud == Hud::Off {
        return ov.into();
    }
    if !app.status.tools.mangohud {
        ov = ov.push(warn("MangoHud isn't installed (pacman -S mangohud)."));
    }
    let layouts: Vec<(Layout, String)> = Layout::ALL.iter().map(|x| (*x, x.label().to_string())).collect();
    ov = ov.push(
        row![text("Layout").size(13).width(70), seg(&layouts, l.hud_layout, |x| Message::Launch(E::HudLayout(x)))]
            .spacing(10)
            .align_y(Alignment::Center),
    );
    ov = ov.push(
        row![
            text("Position").size(13).width(70),
            pick_list(Position::ALL, Some(l.hud_position), |x| Message::Launch(E::HudPosition(x))).text_size(13).width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    ov = ov.push(hint(format!(
        "{} shows or hides it in game. Colours: green near the target, yellow a little under, red well under.",
        mangohud::TOGGLE_KEY.replace("Shift_R", "Right Shift")
    )));
    if l.scaling.enabled && l.hud == Hud::On {
        ov = ov.push(hint("With gamescope upscaling, the launcher shows this overlay with gamescope's mangoapp."));
    }
    if l.hud == Hud::Output && l.cap != launch::Cap::Off && !g.proton {
        ov = ov.push(warn(
            "Native game: MangoHud can't cap the frame rate while it counts generated frames (it would cap those too). Cap it in the game.",
        ));
    }

    // The same overlay from Steam's launch options alone.
    let current = app.steam_options.first().map(|x| x.1.clone()).unwrap_or_default();
    let line = mangohud::steam_line(l, ctx, &current);
    let mut copy = column![
        text("Steam launch options").size(14).font(BOLD),
        hint(if app.with_launcher.contains(&g.appid) {
            "Not needed with the launcher, which already does this. Handy for sharing, or to use the overlay without the launcher."
                .to_string()
        } else {
            "Use this overlay without the launcher: paste these into Steam → Properties → General → Launch options. They replace \
             the current options, with any older MangoHud setup taken out and everything else kept."
                .to_string()
        }),
        mono_box(line.clone()),
        row![btn("Copy MangoHud launch options", Some(Message::CopyMangoHud), primary)],
    ]
    .spacing(8);
    if l.cap != launch::Cap::Off && g.proton {
        copy = copy.push(hint("Includes the frame cap (DXVK / VKD3D). Scaling and the other launcher options need the launcher."));
    }
    ov = ov.push(container(copy).padding(12).width(Length::Fill).style(style::well));
    ov.into()
}

pub fn view<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let l = app.launch_for(g.appid);
    let ctx = app.launch_ctx(g);
    let t = &app.status.tools;
    let mut body = column![launcher_card(app, g)].spacing(18);

    // Frame cap
    let caps = [(Cap::Off, "Off".to_string()), (Cap::Auto, "Auto".to_string()), (Cap::Custom, "Custom".to_string())];
    let mut cap = column![seg(&caps, l.cap, |c| Message::Launch(E::Cap(c)))].spacing(8);
    let effective = launch::cap_fps(&l, &ctx);
    match l.cap {
        Cap::Off => cap = cap.push(hint("No limit. Frame generation is smoothest with a steady cap; Auto picks it for you.")),
        Cap::Auto => {
            cap = cap.push(hint(match effective {
                Some(f) if ctx.fg_multiplier.is_some_and(|m| m > 1) => format!("{f} fps: your refresh rate ÷ the frame-gen multiplier."),
                Some(f) => format!("{f} fps: your refresh rate (frame generation is off)."),
                None => "The display's refresh rate is unknown; use Custom.".into(),
            }))
        }
        Cap::Custom => {
            cap = cap.push(
                row![
                    slider(20.0..=360.0, l.cap_fps.max(20) as f64, |v| Message::Launch(E::CapFps(v.round() as u32))).step(1.0),
                    text(format!("{} fps", l.cap_fps)).size(13).font(BOLD).color(ACCENT).width(64),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
        }
    }
    if l.cap != Cap::Off {
        cap = cap.push(hint(if g.proton {
            "Applied inside the game by DXVK / VKD3D-Proton, so it always limits real frames."
        } else {
            "Native game: applied with MangoHud's limiter (needs MangoHud)."
        }));
    }
    body = body.push(section("FRAME CAP", cap));

    // Scaling (gamescope)
    let s = &l.scaling;
    let mut sc = column![toggle_row(
        "Upscale with gamescope",
        "The game renders at a lower resolution and gamescope scales it up to your screen, like Lossless Scaling's scaling.",
        s.enabled,
        |b| Message::Launch(E::Scaling(b)),
    )]
    .spacing(12);
    if !t.gamescope {
        sc = sc.push(warn("gamescope isn't installed (pacman -S gamescope)."));
    }
    if s.enabled {
        let steps: Vec<(u32, String)> = RENDER_STEPS.iter().map(|(p, _)| (*p, format!("{p}%"))).collect();
        sc = sc.push(seg(&steps, s.render_pct, |p| Message::Launch(E::RenderPct(p))));
        let name = RENDER_STEPS.iter().find(|(p, _)| *p == s.render_pct).map_or("Custom", |(_, n)| n);
        sc = sc.push(hint(match app.status.display {
            Some(d) => format!(
                "{name}: renders {}×{}, shown at {}×{}.",
                d.width * s.render_pct / 100,
                d.height * s.render_pct / 100,
                d.width,
                d.height
            ),
            None => format!("{name}: {}% of your display.", s.render_pct),
        }));
        sc = sc.push(
            row![
                text("Filter").size(13).width(70),
                pick_list(launch::Filter::ALL, Some(s.filter), |f| Message::Launch(E::Filter(f))).text_size(13).width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
        if s.filter.sharpened() {
            sc = sc.push(
                row![
                    text("Sharpness").size(13).width(70),
                    slider(0.0..=100.0, s.sharpness as f64, |v| Message::Launch(E::Sharpness((v / 5.0).round() as u32 * 5))).step(5.0),
                    text(format!("{}%", s.sharpness)).size(13).font(BOLD).color(ACCENT).width(44),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        sc = sc.push(
            row![
                text("Fit").size(13).width(70),
                pick_list(Fit::ALL, Some(s.fit), |f| Message::Launch(E::Fit(f))).text_size(13).width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
        sc = sc.push(toggle_row("Fullscreen", "Otherwise gamescope opens a window.", s.fullscreen, |b| Message::Launch(E::Fullscreen(b))));
        sc = sc.push(toggle_row(
            "Lock the cursor",
            "Always relative mouse: fixes spinning cameras and a cursor that escapes the game.",
            s.grab_cursor,
            |b| Message::Launch(E::GrabCursor(b)),
        ));
        sc = sc.push(toggle_row("Variable refresh rate", "FreeSync / G-Sync, if your display supports it.", s.adaptive_sync, |b| {
            Message::Launch(E::Vrr(b))
        }));
        sc = sc.push(hint("In game: Super+F fullscreen · Super+N sharp pixels · Super+B smooth · Super+I / Super+O sharper / softer."));
    }
    body = body.push(section("SCALING", sc));

    body = body.push(section("MANGOHUD OVERLAY", overlay(app, g, &l, &ctx)));
    body = body.push(section(
        "DISPLAY",
        toggle_row("HDR", "DXVK + Proton HDR, and gamescope's HDR output when upscaling. Needs an HDR display and desktop.", l.hdr, |b| {
            Message::Launch(E::Hdr(b))
        }),
    ));

    // System
    let mut sys = column![].spacing(12);
    sys = sys.push(toggle_row(
        "GameMode",
        if t.gamemode {
            "Feral GameMode: CPU governor and scheduling tuned while the game runs."
        } else {
            "Needs gamemode (pacman -S gamemode)."
        },
        l.gamemode,
        |b| Message::Launch(E::GameMode(b)),
    ));
    if app.status.hybrid() {
        let gpu = app.status.discrete_gpu().map(|g| g.name.clone()).unwrap_or_default();
        sys = sys.push(toggle_row(
            "Use the discrete GPU",
            format!("Start the game on the {gpu} instead of the integrated GPU (like prime-run)."),
            l.dgpu,
            |b| Message::Launch(E::Dgpu(b)),
        ));
    }
    if g.proton {
        sys = sys.push(toggle_row("NTSYNC", "Faster Windows thread sync. Proton 10+ and kernel 6.14+.", l.ntsync, |b| {
            Message::Launch(E::Ntsync(b))
        }));
        sys = sys.push(toggle_row("WoW64 mode", "lsfg-vk's fix for 32-bit games.", l.wow64, |b| Message::Launch(E::Wow64(b))));
        sys = sys.push(toggle_row(
            "Native Wayland",
            "Proton's Wayland driver (experimental). If frame gen stutters, turn it off.",
            l.wayland,
            |b| Message::Launch(E::Wayland(b)),
        ));
    }
    body = body.push(section("SYSTEM", sys));

    // Custom
    let custom = column![
        text("Environment variables").size(13),
        text_input("KEY=value OTHER=\"a b\"", &app.env_text)
            .on_input(|t| Message::Launch(E::Env(t)))
            .padding([8, 10])
            .size(13)
            .style(style::input),
        text("Game arguments").size(13),
        text_input("-dx11 -skipintro", &app.args_text)
            .on_input(|t| Message::Launch(E::Args(t)))
            .padding([8, 10])
            .size(13)
            .style(style::input),
    ]
    .spacing(6);
    body = body.push(section("CUSTOM", custom));

    // Preview
    let plan = launch::plan(&l, &ctx, &["%command%".to_string()]);
    let mut prev = column![mono_box(plan.display())].spacing(8);
    for n in &plan.notes {
        prev = prev.push(warn(n.clone()));
    }
    prev = prev.push(row![space::horizontal(), btn("Reset to defaults", (!l.is_default()).then_some(Message::Launch(E::Reset)), ghost)]);
    body = body.push(section("WHAT THE LAUNCHER WILL RUN", prev));
    body.into()
}
