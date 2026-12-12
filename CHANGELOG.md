# Changelog

All notable changes to this project. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions: `0.x` = pre-release.
Releases are published on GitHub only: `tools/release.py prepare <version> --commit`, then push the tag.


## [Unreleased]

### open-source frame generation, one-click installs, releases (2026-12-11)

- **Engines:** each game's Frame gen tab picks **lsfg-vk**, **OpenFG** (2x–4x) or **FrameFlux** (2x–6x). OpenFG and FrameFlux
  are free and open source, need no Lossless Scaling, and are switched on by the launcher with each project's own variables,
  told your refresh rate. lsfg-vk is kept out of a game that uses another engine (`DISABLE_LSFGVK=1`), and switching a game
  to another engine removes its lsfg-vk profile, so frames are never generated twice. The auto frame cap follows whichever
  engine runs.
- **One-click install** of OpenFG and FrameFlux (the Frame gen tab, Settings → Frame generation engines, or
  `steamtimizer install openfg|frameflux`): for your user only, in `~/.local/share/fg-layers/`, registered as Vulkan layers.
  FrameFlux is the prebuilt layer for your CPU, checked against GitHub's SHA-256; OpenFG is built from its newest commit (it
  publishes no binaries), with any missing build tools named. Update and Remove; a copy installed another way is left alone.
  Shared with Arktimizer.
- Status and Activity say which engine a launch switched on; game cards, filters and `steamtimizer list` show it.
- **Releases:** a version tag builds the Linux AppImage (with a .zsync for AppImageUpdate) and an EXPERIMENTAL portable
  Windows exe, and publishes both on GitHub with SHA256SUMS. CI runs clippy, tests and both builds on every push.
- **AppImage:** the launcher calls the AppImage file itself, so launch options keep working across starts.
- **Windows (experimental):** builds and starts, finds Steam under Program Files and lists your games, with data in
  %APPDATA% / %LOCALAPPDATA%. Frame generation and the launcher are Linux-only, and the app says so.

### first version (2026-12-10)

- lsfg-vk per game (profiles matched by Steam App ID, live multiplier / pause / flow scale / performance mode), the launcher
  with gamescope scaling, frame caps, MangoHud counting generated frames, GameMode, discrete GPU, Proton options; Status,
  Activity, Benchmark, How it works, Settings with backups and undo; the same features from the command line.
