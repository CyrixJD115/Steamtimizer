//! Steamtimizer: pick a Steam game, flip frame generation on, done.
//!
//! GUI first: run with no arguments for the window, or with a subcommand for the CLI. Steamtimizer only reads Steam's
//! manifests and writes lsfg-vk's config file; it never touches games, Steam's files or running processes.

mod cli;
mod gui;
mod run;

use clap::Parser;

fn main() {
    // Behave like a normal Unix tool when piped into `head` and the like: exit quietly instead of panicking.
    // SAFETY: restoring the default signal disposition at start-up.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = cli::Cli::parse();
    if let Some(p) = &cli.config {
        // SAFETY: set once at start-up, before any other thread exists.
        unsafe { std::env::set_var("LSFGVK_CONFIG", p) };
    }
    match cli.cmd {
        None => run_gui(gui::Options::default()),
        Some(cli::Cmd::Gui { screenshot, select, page, tab, scroll }) => run_gui(gui::Options { screenshot, select, page, tab, scroll }),
        Some(cli::Cmd::Run { cmd }) => run::run(cmd),
        Some(cmd) => {
            if let Err(e) = cli::run(cmd) {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
        }
    }
}

fn run_gui(opts: gui::Options) {
    if let Err(e) = gui::run(opts) {
        eprintln!("error: could not start the window: {e}");
        eprintln!("Tip: everything is also available as a command; see `steamtimizer --help`.");
        std::process::exit(1);
    }
}
