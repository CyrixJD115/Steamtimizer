//! "How it works": frame generation, lsfg-vk, scaling and this app, in plain words.

use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Length};

use steamtimizer_core::detect::base_fps;

use super::style::{self, *};
use super::widgets::{header, page};
use super::{App, Message};

fn card<'a>(n: &'a str, title: &'a str, body: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut col =
        column![row![text(n).size(14).font(HEAVY).color(ACCENT), text(title).size(17).font(BOLD)].spacing(10).align_y(Alignment::Center)]
            .spacing(10);
    for b in body {
        col = col.push(b);
    }
    container(col).padding(18).width(Length::Fill).style(style::card).into()
}

fn p(s: impl Into<String>) -> Element<'static, Message> {
    text(s.into()).size(14).color(MUTED).into()
}

fn step(label: &str, sub: &str, hi: bool) -> Element<'static, Message> {
    container(
        column![
            text(label.to_string()).size(14).font(BOLD).color(if hi { ACCENT } else { TEXT }),
            text(sub.to_string()).size(11).color(MUTED)
        ]
        .spacing(2)
        .align_x(Alignment::Center),
    )
    .padding([10, 14])
    .style(if hi { card_hi } else { well })
    .into()
}

fn arrow() -> Element<'static, Message> {
    text("→").size(18).color(FAINT).into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let hz = app.status.refresh().unwrap_or(144);
    let pipeline = row![
        step("Steam", "starts the game\n(+ launcher)", false),
        arrow(),
        step("Game", "DirectX → Vulkan\nvia Proton", false),
        arrow(),
        step("lsfg-vk", "finds the game's\nprofile", true),
        arrow(),
        step("Lossless Scaling", "its DLL makes\nthe extra frames", false),
        arrow(),
        step("gamescope", "optional:\nupscales", false),
        arrow(),
        step("Your screen", "2x–20x frames", false),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(10);

    let body = column![
        card("1", "What frame generation does", vec![
            p("It draws extra in-between frames from the motion between two real ones. At 2x, a game running at 60 fps is shown at 120 fps; at 3x, at 180."),
            p("It makes motion look smoother, not the game respond faster: it adds a little input delay. It suits slower games and controllers better than competitive shooters."),
        ]),
        card("2", "How lsfg-vk hooks into games", vec![
            p("lsfg-vk is a Vulkan layer: Vulkan loads it into every game by itself, Windows games under Proton included. It switches on only when its config names the game that started, and Steamtimizer names each game by its Steam App ID."),
            pipeline.into(),
            p("Lossless Scaling's code makes the frames, so it must be installed on Steam (its 'lsfg-vk' beta branch for lsfg-vk 2.x). You never run it."),
            p("No Lossless Scaling? Pick OpenFG or FrameFlux as the game's engine instead: free, open-source layers that Steamtimizer installs for you in one click (Settings → Frame generation engines). The launcher switches them on, so they need it in the game's launch options."),
        ]),
        card("3", "What changes live, and what needs a restart", vec![
            p("lsfg-vk picks the game's profile once, at start. While the game runs it reloads multiplier, pause, flow scale and performance mode, so you can tune those in-game."),
            p("Turning frame generation on or off, the advanced options, and everything in Scaling & launch take effect the next time the game starts."),
        ]),
        card("4", "Lossless Scaling on Windows vs. here", vec![
            p("lsfg-vk brings Lossless Scaling's frame generation to Linux: fixed multipliers (up to 20x here), flow scale and performance mode. Its other Windows features (the LS1/Anime4K upscalers, adaptive frame generation, cursor and capture options) are not part of lsfg-vk."),
            p("Steamtimizer covers the rest with Linux tools, per game, through its launcher: gamescope for upscaling (FSR, NIS, SGSR, integer, nearest, pixel art), render resolution, sharpness, fullscreen, cursor lock, VRR and HDR; DXVK/VKD3D or MangoHud for the frame cap; MangoHud for the overlay; GameMode; and the discrete GPU on hybrid laptops."),
        ]),
        card("5", "The launcher", vec![
            p("Launch settings need one line in the game's Steam launch options: Steamtimizer's launcher. Steamtimizer adds it for you while Steam is closed (Steam would overwrite it otherwise), or you paste it."),
            p("At every start the launcher reads the game's settings, builds the command, records it (Activity, and the game's Status tab) and starts the game. If anything goes wrong, or Steamtimizer is uninstalled, the game starts unchanged."),
        ]),
        card("6", "Getting a good result", vec![
            p(format!(
                "Cap the game at your refresh rate ÷ multiplier. On a {hz} Hz screen that's {} fps at 2x, {} at 3x, {} at 4x. Frame cap → Auto does it. A steady base rate matters more than a high one.",
                base_fps(hz, 2), base_fps(hz, 3), base_fps(hz, 4)
            )),
            p("Aim for at least ~40 fps before frame generation; below that, the made-up frames smear more."),
            p("Turn off the game's own frame generation (DLSS FG, FSR FG). Upscaling in the game is fine, or use gamescope's."),
            p("GPU-bound? Lower flow scale or turn on performance mode before lowering the multiplier. The Benchmark page shows the cost on your GPU."),
        ]),
        card("7", "If nothing changes in a game", vec![
            p("Check the game's Status tab: it says whether lsfg-vk loaded at the last start and why not."),
            p("Native Linux OpenGL games aren't supported (Vulkan only). 32-bit games: try WoW64 mode. Under gamescope, Steamtimizer turns off gamescope's WSI layer for lsfg-vk's V-Sync pacing."),
            p("Other overlays (MangoHud, vkBasalt) can get in the way; lsfg-vk's own troubleshooting suggests trying without them."),
        ]),
    ]
    .spacing(14)
    .max_width(980);

    page(header("How it works", "frame generation, lsfg-vk, scaling and this app, in plain words", space().into()), body.into())
}
