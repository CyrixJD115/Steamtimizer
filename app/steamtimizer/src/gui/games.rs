//! The Games page: every installed Steam game as a card, and a tabbed panel for the selected one.

use iced::border::{self, Radius};
use iced::widget::{button, column, container, image, pick_list, row, scrollable, space, text, text_input};
use iced::{Alignment, ContentFit, Element, Length, Rectangle};

use steamtimizer_core::launch::Engine;
use steamtimizer_core::steam::Game;
use steamtimizer_core::util::{ago, human_size};

use super::style::{self, *};
use super::widgets::{btn, chip, chip_small, tip};
use super::{App, Filter, Message, Sort, Tab, tab_fg, tab_launch, tab_status};

const CARD_W: f32 = 196.0;
const CARD_IMG_H: f32 = 92.0;
const PANEL_W: f32 = 430.0;

/// Shown on top of the game list in the Windows build.
pub const WINDOWS_NOTE: &str = "EXPERIMENTAL Windows build. Frame generation here uses Linux Vulkan layers (lsfg-vk, OpenFG, FrameFlux) and \
     the launcher is a Linux script, so on Windows Steamtimizer only shows your games and settings. For frame generation on \
     Windows, use the Lossless Scaling app's own per-game profiles.";

fn shown(app: &App) -> Vec<&Game> {
    let q = app.search.trim().to_lowercase();
    let mut v: Vec<&Game> = app
        .games
        .iter()
        .filter(|g| q.is_empty() || g.name.to_lowercase().contains(&q) || g.appid.to_string() == q)
        .filter(|g| match app.filter {
            Filter::All => true,
            Filter::On => app.fg_on(g.appid),
            Filter::Off => !app.fg_on(g.appid),
            Filter::Running => app.running.contains(&g.appid),
        })
        .collect();
    match app.sort {
        Sort::Recent => {}
        Sort::Name => v.sort_by_key(|g| g.name.to_lowercase()),
        Sort::Size => v.sort_by_key(|g| std::cmp::Reverse(g.size_bytes)),
        Sort::FgFirst => v.sort_by_key(|g| !app.fg_on(g.appid)),
    }
    v
}

pub fn view(app: &App) -> Element<'_, Message> {
    let games = shown(app);
    let on = app.enabled_count();
    let filter_btn = |f: Filter, label: &str, n: usize| {
        button(row![text(label.to_string()).size(13).font(BOLD), text(n.to_string()).size(12).color(FAINT)].spacing(6))
            .padding([6, 12])
            .style(style::list_item(app.filter == f))
            .on_press(Message::Filter(f))
    };
    let mut search = row![text_input("Search games…", &app.search).on_input(Message::Search).padding([8, 12]).size(14).style(style::input)]
        .align_y(Alignment::Center)
        .width(210);
    if !app.search.is_empty() {
        search = search.push(button(text("✕").size(13)).style(ghost).padding([4, 8]).on_press(Message::Search(String::new())));
    }
    let mut filters = row![
        filter_btn(Filter::All, "All", app.games.len()),
        filter_btn(Filter::On, "On", on),
        filter_btn(Filter::Off, "Off", app.games.len() - on)
    ]
    .spacing(4);
    if !app.running.is_empty() {
        filters = filters.push(filter_btn(Filter::Running, "Running", app.running.len()));
    }
    let toolbar = row![
        search,
        filters,
        space::horizontal(),
        pick_list(Sort::ALL, Some(app.sort), Message::Sort).text_size(13).padding([6, 10]),
        tip(btn("↻", Some(Message::Rescan), secondary), "Rescan Steam libraries"),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(8);

    let mut cards = row![].spacing(14);
    for g in &games {
        cards = cards.push(card(app, g));
    }
    let grid: Element<'_, Message> = if games.is_empty() {
        let msg = if app.games.is_empty() { "No Steam games found. Is Steam installed for this user?" } else { "No games match." };
        container(text(msg).color(MUTED)).padding(40).into()
    } else {
        cards.wrap().vertical_spacing(14).into()
    };

    let mut problems = column![].spacing(8);
    if cfg!(windows) {
        problems = problems
            .push(container(text(WINDOWS_NOTE).size(13).color(AMBER)).padding([10, 14]).width(Length::Fill).style(style::chip(AMBER)));
    } else if let Some(p) = app.status.problem() {
        problems = problems.push(container(text(p).size(13).color(AMBER)).padding([10, 14]).width(Length::Fill).style(style::chip(AMBER)));
    }
    if let Err(e) = &app.cfg {
        problems = problems.push(
            container(text(format!("Can't read the lsfg-vk config: {e}")).size(13).color(RED))
                .padding([10, 14])
                .width(Length::Fill)
                .style(style::chip(RED)),
        );
    }

    let left = column![
        column![
            text("Games").size(26).font(HEAVY),
            text(format!("{} installed · pick one to set up frame generation and scaling", app.games.len())).size(14).color(MUTED)
        ]
        .spacing(4),
        problems,
        toolbar,
        scrollable(container(grid).padding(iced::Padding { top: 0.0, right: 18.0, bottom: 60.0, left: 0.0 }))
            .height(Length::Fill)
            .width(Length::Fill),
    ]
    .spacing(16)
    .padding(iced::Padding { top: 24.0, right: 10.0, bottom: 0.0, left: 28.0 });

    match app.selected.and_then(|id| app.game(id)) {
        Some(g) => row![left, panel(app, g)].into(),
        None => left.into(),
    }
}

/// The part of an `iw`×`ih` image that fills a `w`×`h` frame, centred (what `ContentFit::Cover` shows).
fn cover_crop(iw: u32, ih: u32, w: f32, h: f32) -> Rectangle<u32> {
    let (iwf, ihf) = (iw as f32, ih as f32);
    if iwf / ihf > w / h {
        let cw = (ihf * w / h).round().clamp(1.0, iwf) as u32;
        Rectangle { x: (iw - cw) / 2, y: 0, width: cw, height: ih }
    } else {
        let ch = (iwf * h / w).round().clamp(1.0, ihf) as u32;
        Rectangle { x: 0, y: (ih - ch) / 2, width: iw, height: ch }
    }
}

/// iced_wgpu 0.14's image shader reads each corner's radius from the opposite corner (its quads are fine), so hand it
/// the corners turned 180°. Recheck when upgrading iced: once fixed upstream, return `r` unchanged.
fn wgpu_image_corners(r: Radius) -> Radius {
    Radius { top_left: r.bottom_right, top_right: r.bottom_left, bottom_right: r.top_left, bottom_left: r.top_right }
}

/// A game's Steam art in a `w`×`h` frame with rounded corners. The image is cropped to the frame first: iced rounds an
/// image's own edges, so with `ContentFit::Cover` the rounding would fall outside the frame and the corners stay square.
pub fn cover<'a>(app: &'a App, g: &'a Game, w: f32, h: f32, corners: impl Into<Radius>) -> Element<'a, Message> {
    let corners = corners.into();
    match app.covers.get(&g.appid) {
        Some((handle, iw, ih)) => image(handle.clone())
            .crop(cover_crop(*iw, *ih, w, h))
            .content_fit(ContentFit::Fill)
            .width(w)
            .height(h)
            .border_radius(wgpu_image_corners(corners))
            .into(),
        None => container(text(initials(&g.name)).size(h * 0.32).font(HEAVY).color(FAINT))
            .width(w)
            .height(h)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(SURFACE_3.into()),
                border: iced::Border { radius: corners, ..Default::default() },
                ..Default::default()
            })
            .into(),
    }
}

pub fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s.to_string() }
}

fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).take(3).collect::<String>().to_uppercase()
}

fn card<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let mut chips = row![].spacing(5).align_y(Alignment::Center);
    let l = app.launch_for(g.appid);
    chips = chips.push(match (l.engine, app.settings_for(g.appid)) {
        (Engine::Lsfg, Some(s)) if s.paused() => chip_small("PAUSED", AMBER),
        (Engine::Lsfg, Some(s)) => chip_small(format!("FG {}", s.summary()), ACCENT),
        (Engine::Lsfg, None) => chip_small("off", FAINT),
        (e, _) if l.open_fg.enabled => chip_small(format!("{} {}x", e.label(), l.open_fg.multiplier), ACCENT),
        (e, _) => chip_small(format!("{} off", e.label()), FAINT),
    });
    if app.with_launcher.contains(&g.appid) {
        chips = chips.push(chip_small("LAUNCHER", BLUE));
    }
    if app.running.contains(&g.appid) {
        chips = chips.push(chip_small("RUNNING", AMBER));
    }
    let body = column![
        cover(app, g, CARD_W - 2.0, CARD_IMG_H, border::top(11.0)),
        column![text(short(&g.name, 22)).size(14).font(BOLD).wrapping(text::Wrapping::None), chips].spacing(8).padding([10, 12]),
    ];
    let b = button(body).width(CARD_W).padding(1).style(style::tile(app.selected == Some(g.appid))).on_press(Message::Select(g.appid));
    if g.name.chars().count() > 22 {
        iced::widget::tooltip(
            b,
            container(text(&g.name).size(12)).padding([6, 10]).style(style::well),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    } else {
        b.into()
    }
}

fn panel<'a>(app: &'a App, g: &'a Game) -> Element<'a, Message> {
    let running = app.running.contains(&g.appid);
    let mut meta = row![].spacing(6).align_y(Alignment::Center);
    meta = meta.push(if g.proton { chip("PROTON", BLUE) } else { chip("NATIVE / NOT RUN YET", FAINT) });
    if running {
        meta = meta.push(chip("RUNNING", AMBER));
    }
    if app.with_launcher.contains(&g.appid) {
        meta = meta.push(chip("LAUNCHER", BLUE));
    }
    let head = column![
        row![
            column![text(&g.name).size(20).font(HEAVY), meta].spacing(8).width(Length::Fill),
            button(text("✕").size(14)).style(ghost).padding([4, 10]).on_press(Message::CloseDetail)
        ]
        .align_y(Alignment::Start),
        text(format!("App ID {} · {} · {}", g.appid, human_size(g.size_bytes), ago(g.last_played))).size(12).color(MUTED),
    ]
    .spacing(8);

    let tab_btn = |t: Tab, label: &'static str| {
        button(text(label).size(13).font(BOLD).align_x(Alignment::Center).width(Length::Fill))
            .width(Length::Fill)
            .padding([7, 4])
            .style(style::nav(app.tab == t))
            .on_press(Message::Tab(t))
    };
    let tabs =
        row![tab_btn(Tab::FrameGen, "Frame gen"), tab_btn(Tab::Launch, "Scaling & launch"), tab_btn(Tab::Status, "Status")].spacing(4);

    let body: Element<'_, Message> = match app.tab {
        Tab::FrameGen => tab_fg::view(app, g),
        Tab::Launch => tab_launch::view(app, g),
        Tab::Status => tab_status::view(app, g),
    };
    let content = column![head, tabs, body].spacing(14);
    let panel = column![
        cover(app, g, PANEL_W, 170.0, 0.0),
        scrollable(container(content).padding(iced::Padding { top: 16.0, right: 22.0, bottom: 60.0, left: 22.0 }))
            .id(super::widgets::PANEL_SCROLL_ID)
            .height(Length::Fill),
    ];
    container(panel).width(PANEL_W).height(Length::Fill).style(style::sidebar).into()
}
