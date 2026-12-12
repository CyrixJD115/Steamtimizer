//! Steamtimizer core: finds your Steam games and gives each one its own lsfg-vk frame-generation profile.
//!
//! How it fits together: lsfg-vk is a Vulkan *implicit* layer, so Vulkan loads it into every game on its own. The layer reads
//! `~/.config/lsfg-vk/conf.toml` and switches frame generation on only when one of the profiles there names the running game
//! (by executable, process name or Steam App ID). Steamtimizer writes one profile per game, named after the game and matched by
//! its Steam App ID, so no Steam launch options are needed, and lsfg-vk reloads the file live while the game runs.
//!
//! Around frame generation, an optional launcher (`steamtimizer-launch %command%`, one line in a game's launch options) applies
//! per-game launch settings: gamescope scaling, frame caps, MangoHud, GameMode, GPU choice, Proton options (see `launch`).
//!
//! Steamtimizer never touches games or running processes. It writes lsfg-vk's config (validated with `lsfg-vk-cli` first,
//! backed up), its own files, and, only when asked and only while Steam is closed, a game's launch options (backed up).

pub mod bench;
pub mod detect;
pub mod diag;
pub mod fglayers;
pub mod launch;
pub mod lsfg;
pub mod mangohud;
pub mod steam;
pub mod steamcfg;
pub mod util;
pub mod vdf;
