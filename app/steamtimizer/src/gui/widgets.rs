//! Shared building blocks: sidebar, toast, buttons, chips, headers, sections, toggle rows, segmented choices.

use iced::widget::{button, column, container, row, scrollable, space, text, toggler, tooltip};
use iced::{Alignment, Color, Element, Length, Theme};

use super::style::{self, *};
use super::{App, Message, Page, ToastKind};

pub fn sidebar(app: &App) -> Element<'_, Message> {
    let mut items = column![].spacing(4);
    for p in Page::ALL {
        let active = app.page == p;
        let mut label = row![
            text(p.glyph()).size(15).width(22).color(if active { ACCENT } else { FAINT }),
            text(p.label()).size(14).font(if active { BOLD } else { iced::Font::DEFAULT }),
        ]
        .align_y(Alignment::Center);
        if p == Page::Bench && app.bench.current.is_some() {
            label = label.push(space::horizontal()).push(chip_small("RUNNING", AMBER));
        }
        if p == Page::Games && !app.running.is_empty() {
            label = label.push(space::horizontal()).push(chip_small(format!("{} running", app.running.len()), AMBER));
        }
        items = items.push(button(label).width(Length::Fill).padding([9, 12]).style(style::nav(active)).on_press(Message::Nav(p)));
    }
    let s = &app.status;
    let check = |ok: bool, label: String| {
        row![
            text(if ok { "●" } else { "○" }).size(11).color(if ok { GREEN } else { RED }),
            text(label).size(12).color(if ok { MUTED } else { TEXT })
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    };
    let mut status = column![
        text("SYSTEM").size(11).color(FAINT).font(BOLD),
        check(s.layer, format!("lsfg-vk {}", s.version.as_deref().unwrap_or(if s.layer { "layer" } else { "missing" }))),
        check(s.dll.is_some(), if s.dll.is_some() { "Lossless Scaling".into() } else { "Lossless Scaling missing".into() }),
        check(app.cfg.is_ok(), if app.cfg.is_ok() { "Config OK".into() } else { "Config unreadable".into() }),
    ]
    .spacing(5);
    if let Some(d) = s.display {
        status = status.push(text(format!("{}×{} @ {} Hz", d.width, d.height, d.refresh)).size(12).color(FAINT));
    }
    if let Some(g) = s.discrete_gpu() {
        status = status.push(text(g.name.replace("NVIDIA GeForce ", "")).size(12).color(FAINT));
    }
    let on = app.enabled_count();
    container(
        column![
            column![
                row![text("Steam").size(26).font(HEAVY).color(TEXT), text("timizer").size(26).font(HEAVY).color(ACCENT)],
                text("frame gen & scaling for Steam").size(12).color(MUTED),
            ],
            space().height(18),
            items,
            space::vertical(),
            container(
                column![
                    text("FRAME GEN ON").size(11).color(FAINT).font(BOLD),
                    text(format!("{on} of {} games", app.games.len())).size(13).color(if on > 0 { ACCENT } else { MUTED }),
                ]
                .spacing(2)
            )
            .padding(12)
            .width(Length::Fill)
            .style(well),
            container(status).padding(12).width(Length::Fill).style(well),
            text(format!("v{} · unofficial; uses lsfg-vk", env!("CARGO_PKG_VERSION"))).size(11).color(FAINT),
        ]
        .spacing(8)
        .padding([24, 16]),
    )
    .width(236)
    .height(Length::Fill)
    .style(style::sidebar)
    .into()
}

pub fn toast(msg: &str, kind: ToastKind) -> Element<'_, Message> {
    let c = match kind {
        ToastKind::Info => BLUE,
        ToastKind::Ok => GREEN,
        ToastKind::Error => RED,
    };
    container(
        row![
            container(space().width(4).height(28)).style(fill(c, 2.0)),
            text(msg).size(14).width(Length::Fill),
            button(text("✕").size(13)).style(ghost).padding([2, 8]).on_press(Message::DismissToast),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([10, 12])
    .max_width(560)
    .style(style::toast(c))
    .into()
}

pub fn btn<'a>(
    label: impl text::IntoFragment<'a>,
    msg: Option<Message>,
    style: fn(&Theme, button::Status) -> button::Style,
) -> button::Button<'a, Message> {
    button(text(label).size(14).font(BOLD)).padding([8, 14]).style(style).on_press_maybe(msg)
}

pub fn chip<'a>(label: impl text::IntoFragment<'a>, c: Color) -> Element<'a, Message> {
    container(text(label).size(11).font(BOLD).color(c)).padding([2, 8]).style(style::chip(c)).into()
}

pub fn chip_small<'a>(label: impl text::IntoFragment<'a>, c: Color) -> Element<'a, Message> {
    container(text(label).size(10).font(BOLD).color(c)).padding([1, 6]).style(style::chip(c)).into()
}

/// A page header: title, subtitle, and something on the right.
pub fn header<'a>(title: &'a str, sub: impl text::IntoFragment<'a>, right: Element<'a, Message>) -> Element<'a, Message> {
    row![column![text(title).size(26).font(HEAVY), text(sub).size(14).color(MUTED)].spacing(4), space::horizontal(), right]
        .align_y(Alignment::Center)
        .into()
}

/// A full page: header and a scrolling body.
/// Scrollables a screenshot can scroll (--scroll): the page body and the game panel.
pub const SCROLL_ID: &str = "page";
pub const PANEL_SCROLL_ID: &str = "panel";

pub fn page<'a>(head: Element<'a, Message>, body: Element<'a, Message>) -> Element<'a, Message> {
    column![
        container(head).padding(iced::Padding { top: 0.0, right: 28.0, bottom: 0.0, left: 0.0 }),
        scrollable(container(body).padding(iced::Padding { top: 0.0, right: 28.0, bottom: 60.0, left: 0.0 }))
            .id(SCROLL_ID)
            .height(Length::Fill),
    ]
    .spacing(18)
    .padding(iced::Padding { top: 24.0, right: 0.0, bottom: 0.0, left: 28.0 })
    .into()
}

pub fn section<'a>(title: &'a str, body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![text(title).size(11).font(BOLD).color(FAINT), body.into()].spacing(8).into()
}

pub fn card<'a>(title: &'a str, body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(column![text(title).size(16).font(BOLD), body.into()].spacing(12)).padding(18).width(Length::Fill).style(style::card).into()
}

/// A labelled switch with a line of explanation.
pub fn toggle_row<'a>(
    label: impl text::IntoFragment<'a>,
    hint: impl text::IntoFragment<'a>,
    on: bool,
    msg: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        column![text(label).size(14), text(hint).size(12).color(MUTED)].spacing(2).width(Length::Fill),
        toggler(on).on_toggle(msg).size(20),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

/// A row of equal buttons, one selected.
pub fn seg<'a, T: Copy + PartialEq + 'a>(options: &[(T, String)], sel: T, msg: impl Fn(T) -> Message) -> Element<'a, Message> {
    let mut r = row![].spacing(6);
    for (v, label) in options {
        let on = *v == sel;
        r = r.push(
            button(text(label.clone()).size(13).font(BOLD).align_x(Alignment::Center).width(Length::Fill))
                .width(Length::Fill)
                .padding([8, 4])
                .style(style::tile(on))
                .on_press(msg(*v)),
        );
    }
    r.into()
}

pub fn hint<'a>(s: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(s).size(12).color(MUTED).into()
}

pub fn warn<'a>(s: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(s).size(12).color(AMBER).into()
}

pub fn mono_box<'a>(s: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    container(text(s).size(12).font(MONO).wrapping(text::Wrapping::WordOrGlyph)).padding([8, 10]).width(Length::Fill).style(well).into()
}

pub fn tip<'a>(content: impl Into<Element<'a, Message>>, tip: &'a str) -> Element<'a, Message> {
    tooltip(content, container(text(tip).size(12)).padding([6, 10]).style(style::well), tooltip::Position::Bottom).into()
}
