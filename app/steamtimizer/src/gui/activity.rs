//! The Activity page: every recorded start through the launcher, newest first, with whether frame generation loaded.

use iced::widget::{button, column, row, space, text};
use iced::{Alignment, Element, Length};

use steamtimizer_core::util::ago_short;

use super::games::{cover, short};
use super::style::{self, *};
use super::widgets::{card, header, hint, page};
use super::{App, Message, tab_status::verdict};

pub fn view(app: &App) -> Element<'_, Message> {
    let mut list = column![].spacing(8);
    for (id, rec) in &app.launches {
        let Some(g) = app.game(*id) else { continue };
        let (line, c) = verdict(*id, rec);
        let item = row![
            cover(app, g, 120.0, 56.0, 6.0),
            column![text(short(&g.name, 48)).size(14).font(BOLD), text(line).size(12).color(c)].spacing(4).width(Length::Fill),
            text(format!("{} ago", ago_short(rec.time))).size(12).color(MUTED),
        ]
        .spacing(14)
        .align_y(Alignment::Center);
        list = list.push(button(item).width(Length::Fill).padding(8).style(style::tile(false)).on_press(Message::Select(*id)));
    }
    let body: Element<'_, Message> = if app.launches.is_empty() {
        card(
            "Nothing yet",
            column![
                hint("Starts are recorded when a game runs through Steamtimizer's launcher."),
                hint("Pick a game, open Scaling & launch, and add the launcher to its Steam launch options. Its next start appears here."),
            ]
            .spacing(6),
        )
    } else {
        list.into()
    };
    page(
        header("Activity", "recent starts through the launcher, and whether frame generation loaded", space().into()),
        column![body].max_width(980).into(),
    )
}
