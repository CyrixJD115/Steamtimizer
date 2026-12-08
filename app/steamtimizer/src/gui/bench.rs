//! The Benchmark page: how fast lsfg-vk itself runs on a GPU, at each quality setting, without a game.

use iced::widget::{column, container, pick_list, row, space, text};
use iced::{Alignment, Element, Length};

use steamtimizer_core::bench::Result_;

use super::style::{self, *};
use super::widgets::{btn, card, header, hint, page, seg, warn};
use super::{App, Message, Res};

fn res_options(app: &App) -> Vec<Res> {
    let mut v = vec![Res(1280, 720), Res(1920, 1080), Res(2560, 1440), Res(3840, 2160)];
    if let Some(d) = app.status.display
        && !v.contains(&Res(d.width, d.height))
    {
        v.push(Res(d.width, d.height));
    }
    v
}

fn bar<'a>(frac: f32, c: iced::Color) -> Element<'a, Message> {
    let f = (frac.clamp(0.0, 1.0) * 1000.0) as u16;
    row![
        container(space().height(10)).width(Length::FillPortion(f.max(1))).style(style::fill(c, 3.0)),
        container(space().height(10)).width(Length::FillPortion((1000 - f).max(1))).style(style::fill(SURFACE_3, 3.0)),
    ]
    .into()
}

fn result_row<'a>(app: &'a App, r: &'a Result_, max: f64) -> Element<'a, Message> {
    let label = format!("flow {:.0}%{}", r.run.flow_scale * 100.0, if r.run.performance_mode { " · perf" } else { "" });
    // Headroom: how much of lsfg-vk's capacity a game at the ideal base rate would use.
    let need = app.status.refresh().map(|hz| hz as f64 / r.run.multiplier.max(1) as f64);
    let (verdict, c) = match need {
        Some(n) if r.base_fps >= n * 3.0 => ("plenty of headroom", GREEN),
        Some(n) if r.base_fps >= n * 1.5 => ("fine", ACCENT),
        Some(n) if r.base_fps >= n => ("tight: may cost game fps", AMBER),
        Some(_) => ("too slow for your screen", RED),
        None => ("", MUTED),
    };
    row![
        text(label).size(13).width(150),
        container(bar((r.base_fps / max) as f32, c)).width(Length::Fill),
        text(format!("{:.0} in / {:.0} out fps", r.base_fps, r.output_fps)).size(13).font(BOLD).width(170),
        text(verdict).size(12).color(c).width(160),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let b = &app.bench;
    let busy = b.current.is_some();
    let gpus: Vec<String> = app.status.gpus.iter().map(|g| g.name.clone()).collect();
    let mults: Vec<(u32, String)> = [2, 3, 4, 6, 8].iter().map(|m| (*m, format!("{m}x"))).collect();

    let mut setup = column![
        row![text("GPU").size(13).width(90), pick_list(gpus, b.gpu.clone(), Message::BenchGpu).text_size(13).width(Length::Fill),]
            .spacing(10)
            .align_y(Alignment::Center),
        row![
            text("Resolution").size(13).width(90),
            pick_list(res_options(app), b.res, Message::BenchRes).text_size(13).width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![text("Multiplier").size(13).width(90), seg(&mults, b.mult, Message::BenchMult)].spacing(10).align_y(Alignment::Center),
        row![
            btn("Run full test (~30 s)", (!busy).then_some(Message::BenchSweep), primary),
            btn("Quick run (5 s)", (!busy).then_some(Message::BenchOne), secondary),
            btn("Stop", (busy && !b.queue.is_empty()).then_some(Message::BenchStop), ghost),
        ]
        .spacing(8),
    ]
    .spacing(12);
    if app.status.gpus.is_empty() {
        setup = setup.push(warn("No GPU list: install vulkan-tools (pacman -S vulkan-tools). The default GPU is used."));
    }
    if app.status.hybrid() {
        setup = setup.push(hint(
            "This machine has two GPUs. lsfg-vk runs on whichever GPU the game uses, so test the one your games run on (usually the discrete one).",
        ));
    }
    if !app.running.is_empty() {
        setup = setup.push(warn("A game is running and sharing the GPU: results will be lower than they really are."));
    }

    let mut out = column![].spacing(10);
    if let Some(r) = &b.current {
        let left = b.queue.len();
        out = out.push(
            text(format!(
                "Running: flow {:.0}%{}…{}",
                r.flow_scale * 100.0,
                if r.performance_mode { ", performance mode" } else { "" },
                if left > 0 { format!(" ({left} more to go)") } else { String::new() }
            ))
            .size(13)
            .color(AMBER),
        );
    }
    if let Some(e) = &b.error {
        out = out.push(text(e.clone()).size(13).color(RED));
    }
    let max = b.results.iter().map(|r| r.base_fps).fold(1.0, f64::max);
    for r in &b.results {
        out = out.push(result_row(app, r, max));
    }
    if b.results.is_empty() && !busy && b.error.is_none() {
        out = out.push(hint("No results yet. The full test measures every flow scale with and without performance mode."));
    }

    let explain = column![
        hint("\"In\" is how many real frames per second lsfg-vk can process at these settings; \"out\" is what it would show."),
        hint(match app.status.refresh() {
            Some(hz) => format!(
                "On your {hz} Hz screen at {}x the game runs at {} fps, so lsfg-vk needs to manage at least that, and ideally far more, since it shares the GPU with the game.",
                b.mult,
                hz / b.mult.max(1)
            ),
            None => "lsfg-vk shares the GPU with the game, so more headroom means less fps taken from the game.".into(),
        }),
        hint("Pick the best-looking row that still says fine or better, then set that flow scale and performance mode for your games."),
    ]
    .spacing(6);

    page(
        header("Benchmark", "how fast lsfg-vk runs on your GPU, without a game", space().into()),
        column![card("Setup", setup), card("Results", out), card("Reading the results", explain)].spacing(14).max_width(980).into(),
    )
}
