//! The look (shared with Arktimizer): a calm dark theme with one teal accent, amber for warnings, red for risk.

use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, font, theme};

pub const BG: Color = rgb(0x0d, 0x10, 0x15);
pub const SIDEBAR: Color = rgb(0x0a, 0x0c, 0x10);
pub const SURFACE: Color = rgb(0x14, 0x18, 0x1f);
pub const SURFACE_2: Color = rgb(0x1a, 0x1f, 0x28);
pub const SURFACE_3: Color = rgb(0x22, 0x28, 0x33);
pub const BORDER: Color = rgb(0x25, 0x2c, 0x38);
pub const TEXT: Color = rgb(0xe6, 0xe9, 0xef);
pub const MUTED: Color = rgb(0x8a, 0x93, 0xa5);
pub const FAINT: Color = rgb(0x5c, 0x65, 0x76);
pub const ACCENT: Color = rgb(0x2e, 0xc4, 0xa6);
pub const ACCENT_DIM: Color = rgb(0x17, 0x4d, 0x44);
pub const AMBER: Color = rgb(0xf5, 0xa5, 0x24);
pub const RED: Color = rgb(0xf8, 0x71, 0x71);
pub const GREEN: Color = rgb(0x4a, 0xde, 0x80);
pub const BLUE: Color = rgb(0x60, 0xa5, 0xfa);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

pub fn theme() -> Theme {
    Theme::custom(
        "Steamtimizer",
        theme::Palette { background: BG, text: TEXT, primary: ACCENT, success: GREEN, warning: AMBER, danger: RED },
    )
}

pub const BOLD: Font = Font { weight: font::Weight::Semibold, ..Font::DEFAULT };
pub const HEAVY: Font = Font { weight: font::Weight::Bold, ..Font::DEFAULT };
pub const MONO: Font = Font::MONOSPACE;

fn radius(r: f32) -> iced::border::Radius {
    r.into()
}

pub fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border { color: BORDER, width: 1.0, radius: radius(12.0) },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn card_hi(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE_2)),
        border: Border { color: ACCENT_DIM, width: 1.0, radius: radius(12.0) },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn sidebar(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR)),
        border: Border { color: BORDER, width: 0.0, radius: radius(0.0) },
        ..Default::default()
    }
}

pub fn well(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR)),
        border: Border { color: BORDER, width: 1.0, radius: radius(8.0) },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

pub fn chip(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(alpha(c, 0.14))),
        border: Border { color: alpha(c, 0.35), width: 1.0, radius: radius(999.0) },
        text_color: Some(c),
        ..Default::default()
    }
}

pub fn fill(c: Color, r: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: radius(r) },
        ..Default::default()
    }
}

pub fn toast(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(SURFACE_2)),
        border: Border { color: c, width: 1.0, radius: radius(10.0) },
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.5), offset: Vector::new(0.0, 6.0), blur_radius: 20.0 },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

fn btn(bg: Option<Color>, fg: Color, border: Color, status: button::Status) -> button::Style {
    let (bg, fg) = match status {
        button::Status::Hovered => (bg.map(|c| lighten(c, 0.08)).or(Some(alpha(TEXT, 0.06))), fg),
        button::Status::Pressed => (bg.map(|c| lighten(c, -0.04)).or(Some(alpha(TEXT, 0.1))), fg),
        button::Status::Disabled => (bg.map(|c| alpha(c, 0.35)), alpha(fg, 0.4)),
        button::Status::Active => (bg, fg),
    };
    button::Style {
        background: bg.map(Background::Color),
        text_color: fg,
        border: Border { color: border, width: if border.a > 0.0 { 1.0 } else { 0.0 }, radius: radius(8.0) },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn lighten(c: Color, d: f32) -> Color {
    Color { r: (c.r + d).clamp(0.0, 1.0), g: (c.g + d).clamp(0.0, 1.0), b: (c.b + d).clamp(0.0, 1.0), a: c.a }
}

pub fn primary(_: &Theme, s: button::Status) -> button::Style {
    btn(Some(ACCENT), rgb(0x04, 0x1a, 0x16), Color::TRANSPARENT, s)
}

pub fn secondary(_: &Theme, s: button::Status) -> button::Style {
    btn(Some(SURFACE_3), TEXT, BORDER, s)
}

pub fn ghost(_: &Theme, s: button::Status) -> button::Style {
    btn(None, MUTED, Color::TRANSPARENT, s)
}

pub fn danger(_: &Theme, s: button::Status) -> button::Style {
    btn(Some(alpha(RED, 0.16)), RED, alpha(RED, 0.4), s)
}

pub fn amber(_: &Theme, s: button::Status) -> button::Style {
    btn(Some(alpha(AMBER, 0.16)), AMBER, alpha(AMBER, 0.45), s)
}

pub fn nav(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let mut st =
            if active { btn(Some(alpha(ACCENT, 0.13)), ACCENT, Color::TRANSPARENT, s) } else { btn(None, MUTED, Color::TRANSPARENT, s) };
        if !active && matches!(s, button::Status::Hovered) {
            st.text_color = TEXT;
        }
        st
    }
}

pub fn list_item(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let mut st = if active { btn(Some(SURFACE_3), TEXT, BORDER, s) } else { btn(None, MUTED, Color::TRANSPARENT, s) };
        if !active && matches!(s, button::Status::Hovered) {
            st.text_color = TEXT;
        }
        st
    }
}

pub fn tile(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let border = if selected { ACCENT } else { BORDER };
        let bg = match s {
            button::Status::Hovered => SURFACE_2,
            _ if selected => SURFACE_2,
            _ => SURFACE,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT,
            border: Border { color: border, width: if selected { 1.5 } else { 1.0 }, radius: radius(12.0) },
            shadow: if selected {
                Shadow { color: alpha(ACCENT, 0.16), offset: Vector::new(0.0, 0.0), blur_radius: 18.0 }
            } else {
                Shadow::default()
            },
            snap: true,
        }
    }
}

pub fn input(_: &Theme, s: text_input::Status) -> text_input::Style {
    let border = match s {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered => SURFACE_3,
        _ => BORDER,
    };
    text_input::Style {
        background: Background::Color(SIDEBAR),
        border: Border { color: border, width: 1.0, radius: radius(8.0) },
        icon: MUTED,
        placeholder: FAINT,
        value: TEXT,
        selection: alpha(ACCENT, 0.35),
    }
}
