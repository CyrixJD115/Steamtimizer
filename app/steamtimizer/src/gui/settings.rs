//! Settings: lsfg-vk's global options, the machine as Steamtimizer sees it, files, backups and undo.

use iced::widget::{column, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length};

use steamtimizer_core::launch::{log_dir, store_path};
use steamtimizer_core::util::{backup_dir, lsfg_config_path};
use steamtimizer_core::{lsfg, steam, steamcfg};

use super::style::{self, *};
use super::widgets::{btn, card, header, hint, page, toggle_row, warn};
use super::{App, Message};

fn kv<'a>(k: &'a str, v: String) -> Element<'a, Message> {
    row![text(k).size(13).color(MUTED).width(190), text(v).size(13).font(MONO)].spacing(10).into()
}

const LEVELS: [&str; 4] = ["error", "warning", "info", "debug"];

pub fn view(app: &App) -> Element<'_, Message> {
    let path = lsfg_config_path();
    let s = &app.status;

    let global: Element<'_, Message> = match &app.cfg {
        Ok(cfg) => {
            let level = cfg.log_level();
            let mut c = column![
                toggle_row(
                    "Allow FP16",
                    "Half-precision maths: faster on most GPUs. Turn off only if you see corruption.",
                    cfg.allow_fp16(),
                    Message::Fp16
                ),
                row![
                    column![text("Log level").size(14), hint("How much lsfg-vk writes to its log (Status tab).")]
                        .spacing(2)
                        .width(Length::Fill),
                    pick_list(LEVELS.map(String::from).to_vec(), Some(level), Message::LogLevel).text_size(13),
                ]
                .align_y(Alignment::Center),
                column![
                    text("Lossless Scaling DLL").size(14),
                    hint("Leave empty: lsfg-vk finds it in your Steam libraries. Set a path if Lossless Scaling lives somewhere unusual."),
                    row![
                        text_input(&s.dll.as_ref().map(|p| p.display().to_string()).unwrap_or_default(), &app.dll_text)
                            .on_input(Message::DllInput)
                            .on_submit(Message::DllSave)
                            .padding([8, 10])
                            .size(13)
                            .style(style::input),
                        btn("Save", Some(Message::DllSave), secondary),
                        btn("Clear", cfg.dll_override().map(|_| Message::DllClear), ghost),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6),
            ]
            .spacing(14);
            let others: Vec<String> = cfg
                .profiles
                .iter()
                .filter(|p| !p.active_in.iter().any(|a| a.parse::<u32>().is_ok_and(|id| app.game(id).is_some())))
                .map(|p| format!("{} ({})", p.name, if p.active_in.is_empty() { "matches nothing".into() } else { p.active_in.join(", ") }))
                .collect();
            if !others.is_empty() {
                c = c.push(hint("Other profiles in the file (made elsewhere, left as they are):"));
                for o in others {
                    c = c.push(text(format!("• {o}")).size(12).font(MONO).color(FAINT));
                }
            }
            c.into()
        }
        Err(e) => text(format!("The config can't be read: {e}")).size(13).color(RED).into(),
    };

    let mut machine = column![
        kv(
            "lsfg-vk",
            s.version.clone().map(|v| format!("{v}{}", if s.cli { "" } else { " (no lsfg-vk-cli)" })).unwrap_or_else(|| "not found".into())
        ),
        kv("Lossless Scaling branch", s.ls_branch.clone().unwrap_or_else(|| "not installed".into())),
        kv("Display", s.display.map(|d| format!("{}×{} @ {} Hz", d.width, d.height, d.refresh)).unwrap_or_else(|| "unknown".into())),
    ]
    .spacing(8);
    for g in &s.gpus {
        machine = machine.push(kv(if g.discrete { "GPU (discrete)" } else { "GPU (integrated)" }, g.name.clone()));
    }
    let yes = |b: bool| if b { "installed" } else { "not installed" }.to_string();
    machine = machine.push(kv("gamescope", yes(s.tools.gamescope)));
    machine = machine.push(kv("MangoHud", yes(s.tools.mangohud)));
    machine = machine.push(kv("GameMode", yes(s.tools.gamemode)));
    if s.ls_branch.as_deref().is_some_and(|b| b != "lsfg-vk") && s.version.as_deref().is_some_and(|v| v.starts_with('2')) {
        machine =
            machine.push(warn("lsfg-vk 2.x expects Lossless Scaling's 'lsfg-vk' beta: Steam → Lossless Scaling → Properties → Betas."));
    }

    let paths = column![
        kv("lsfg-vk config", path.display().to_string()),
        kv("Launch settings", store_path().display().to_string()),
        kv("Launcher", steamcfg::launcher_path().display().to_string()),
        kv("Launch logs", log_dir().display().to_string()),
        kv("Backups", backup_dir().display().to_string()),
        kv("Steam libraries", steam::libraries().iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n")),
        row![
            btn("Open config folder", path.parent().map(|p| Message::Open(p.to_path_buf())), secondary),
            btn("Open backups", Some(Message::Open(backup_dir())), secondary),
            btn("Open logs", Some(Message::Open(log_dir())), secondary),
        ]
        .spacing(8),
    ]
    .spacing(8);

    let backups = lsfg::backups();
    let (label, note) = match (&app.session_backup, backups.first()) {
        (Some(_), _) => (
            "Undo this session's changes",
            "Puts back the config as it was before your first change since opening Steamtimizer.".to_string(),
        ),
        (None, Some(b)) => (
            "Restore the newest backup",
            format!(
                "No changes yet this session. This restores {}.",
                b.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
            ),
        ),
        (None, None) => ("Undo", "Nothing to undo yet.".to_string()),
    };
    let undo = column![
        hint("Before its first change in each session, Steamtimizer copies lsfg-vk's config to the backups folder. Restoring backs up the current file too, so a restore can be undone. Steam launch-option edits are backed up there as well."),
        hint(format!("{} config backup(s) so far. {note}", backups.len())),
        row![btn(label, (app.session_backup.is_some() || !backups.is_empty()).then_some(Message::Undo), danger)],
    ]
    .spacing(8);

    let mut body =
        column![card("lsfg-vk global options", global), card("This machine", machine), card("Undo", undo), card("Where things are", paths)]
            .spacing(14)
            .max_width(980);
    if let Some(e) = &app.store_error {
        body = body.push(warn(format!("Launch settings couldn't be read (using defaults): {e}")));
    }
    page(
        header(
            "Settings",
            "lsfg-vk's global options, your machine, files and backups",
            btn("↻ Rescan", Some(Message::Rescan), secondary).into(),
        ),
        body.into(),
    )
}
