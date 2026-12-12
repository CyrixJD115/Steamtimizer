# Steamtimizer

*Frame generation and scaling for your Steam games on Linux: lsfg-vk per game, or the free open-source OpenFG and
FrameFlux, plus gamescope, frame caps, MangoHud and more, from one window.*

**Unofficial. Not affiliated with Valve, Lossless Scaling, or the lsfg-vk, OpenFG or FrameFlux projects.** For lsfg-vk
you need your own copy of [Lossless Scaling](https://store.steampowered.com/app/993090/Lossless_Scaling/) on Steam (its
`lsfg-vk` beta branch for lsfg-vk 2.x) and [lsfg-vk](https://lsfg-vk.dev) installed (Arch: `yay -S lsfg-vk`). Without
Lossless Scaling, install [OpenFG](https://github.com/sky-is-green/openfg) or
[FrameFlux](https://github.com/Project-BIG-official/FrameFlux) from Steamtimizer in one click (see below). Optional:
`gamescope`, `mangohud`, `gamemode`, `vulkan-tools`.

Steamtimizer scans every Steam library on the machine and shows your games with their Steam art. Pick a game and use its
three tabs:

| Tab | What it does | Needs |
|---|---|---|
| **Frame gen** | the engine (lsfg-vk, OpenFG or FrameFlux, with an Install button when it's missing); for lsfg-vk: on/off, presets, multiplier 2x–20x, pause (1x, live), flow scale, performance mode, V-Sync and swapchain options, splitting shared profiles; for OpenFG (2x–4x) and FrameFlux (2x–6x): on/off, multiplier, performance mode | nothing else for lsfg-vk; the launcher for OpenFG and FrameFlux |
| **Scaling & launch** | frame cap (auto = refresh ÷ multiplier), gamescope upscaling (render 33–100 %, FSR / NIS / SGSR / linear / nearest / pixel, sharpness, fit, fullscreen, cursor lock, VRR), HDR, MangoHud overlay counting the game's frames or every frame shown (layout, position, and a copyable Steam line that needs no launcher), GameMode, discrete GPU on hybrid laptops, NTSYNC, WoW64, Proton Wayland, your own variables and game arguments, and a preview of the exact command | the launcher (one line in Steam) |
| **Status** | the last start through the launcher: the command it ran and whether lsfg-vk really loaded, from lsfg-vk's own log | the launcher |

Also: **Benchmark** (how fast lsfg-vk runs on each of your GPUs at every quality setting, no game needed),
**Activity** (every start and whether frame generation loaded), **How it works**, and **Settings** (FP16, log level,
DLL path, install / update / remove OpenFG and FrameFlux, your machine, files, undo).

## Lossless Scaling on Windows vs. here

lsfg-vk brings Lossless Scaling's *frame generation* to Linux: fixed multipliers, flow scale and performance mode.
Lossless Scaling's other Windows features (the LS1 / Anime4K / xBR upscalers, adaptive frame generation, its cursor and
capture options) are not part of lsfg-vk, so no Linux tool can switch them on. Steamtimizer covers the same ground with
Linux tools instead:

| Lossless Scaling (Windows) | Steamtimizer (Linux) |
|---|---|
| LSFG 2x/3x/4x, up to 20x | lsfg-vk, 2x–20x, live changes |
| Flow scale, performance mode | the same, live |
| Scaling: FSR, NIS, integer, nearest, sharpness | gamescope: FSR, NIS, SGSR, linear, nearest, pixel, integer fit, sharpness |
| Resolution scale | gamescope render size (100 / 77 / 67 / 59 / 50 / 33 %) |
| Clip/hide cursor | gamescope's cursor lock |
| Frame limit / VRR / HDR | DXVK / VKD3D or MangoHud limiter, gamescope VRR and HDR |
| FPS overlay | MangoHud, before or after frame generation |
| GPU selection | PRIME offload to the discrete GPU |

## How it works

1. **lsfg-vk is a Vulkan layer.** Vulkan loads it into every game by itself, including Windows games under Proton. It
   switches on only for games named in `~/.config/lsfg-vk/conf.toml`. **Frame gen** writes one profile per game there,
   matched by the game's Steam App ID, which Steam hands every game it starts. No launch options needed.
2. lsfg-vk picks a profile once, at start. While the game runs it reloads **multiplier, pause, flow scale and
   performance mode**, so those apply live. Turning a game on or off and the advanced options apply next start.
3. **Scaling & launch** settings need Steamtimizer's launcher in the game's Steam launch options:
   `~/.local/share/steamtimizer/steamtimizer-launch %command%`. Steamtimizer adds it for you while Steam is closed
   (Steam overwrites its config while running), or you copy the line. At every start the launcher reads the game's
   settings, builds the command (variables, `gamemoderun`, `gamescope … --`), records it, and starts the game.

Profiles made in `lsfg-vk-ui` or by hand keep working and are left alone: it's the same file.

### OpenFG and FrameFlux (no Lossless Scaling needed)

Both are open-source Vulkan layers like lsfg-vk. Pick one in a game's **Frame gen** tab; the launcher switches it on at
start with the project's own variables (`OPENFG_ENABLE=1 OPENFG_MULTIPLIER=…`, `ENABLE_FRAMEFLUX=1 FRAMEFLUX_MULTIPLIER=…`,
each told your refresh rate), and keeps lsfg-vk out of that game with `DISABLE_LSFGVK=1` so frames are never generated
twice. Switching a game to another engine removes its lsfg-vk profile.

**Install** (Frame gen tab or Settings, or `steamtimizer install openfg|frameflux`) puts them in
`~/.local/share/fg-layers/` for your user, no password, and registers them in `~/.local/share/vulkan/implicit_layer.d/`:

- **FrameFlux** (LGPL-2.1): the prebuilt layer for your CPU (x86-64-v4, v3 or v2) from the project's latest GitHub release,
  checked against the SHA-256 GitHub lists for it.
- **OpenFG** (MIT) publishes no binaries, so Steamtimizer builds the newest commit of its `main` branch with CMake, as the
  project's own script does (about a minute on a laptop). It needs a C++ compiler, CMake, Ninja, glslc, glslangValidator
  and Python 3; if any is missing it says which, with the command for your distribution (Arch: `sudo pacman -S --needed
  base-devel cmake ninja shaderc glslang python`).

**Update** fetches the newest version again; **Remove** deletes both the files and the layer registration. A copy you
installed another way (a package, the project's own script) is detected and left alone. Arktimizer uses the same folder,
so a layer installed by one is seen, updated and removable by the other. Both projects are young (OpenFG is a preview
tested on AMD RDNA3; FrameFlux publishes no test results): try them in single player first.

### MangoHud and generated frames

With the usual `mangohud %command%` (or `MANGOHUD=1`), MangoHud loads *above* lsfg-vk and its counter shows only the frames
the game renders: 72 fps at 2x on a 144 Hz screen, even though you see 144. Steamtimizer's **All frames** overlay enables
MangoHud by name instead (`VK_INSTANCE_LAYERS=VK_LAYER_MANGOHUD_overlay_x86_64:…`). The Vulkan loader places named
layers below implicit ones, so MangoHud sits between lsfg-vk and the driver and counts every frame shown, generated
ones included (marked **FG**). Checked with `VK_LOADER_DEBUG=layer`; the approach from MangoHud issue #1732.

Each game gets its own MangoHud config in `~/.config/steamtimizer/mangohud/<appid>.conf` (layout, position, and colours
against your refresh rate). Your own `MangoHud.conf` is never touched. The launcher applies it, or, without the launcher,
**Copy MangoHud launch options** gives you a Steam line that replaces any older MangoHud setup in the game's launch
options and keeps the rest. `steamtimizer mangohud <game>` prints the same line. Right Shift + F12 shows or hides it.

### Safety

- A launch is never blocked: if Steamtimizer fails, or is uninstalled, the launcher starts the game unchanged.
- Every new lsfg-vk config is checked with `lsfg-vk-cli validate` **before** it replaces the old one, and the first change
  in each session backs it up to `~/.local/state/steamtimizer/backups/`. **Settings → Undo** restores it (and a restore
  can itself be undone).
- Steam's `localconfig.vdf` is only written while Steam is closed, after a backup to the same folder, and is read back
  to check the edit before it replaces the original.
- Launch settings live in `~/.config/steamtimizer/games.toml`; logs in `~/.local/state/steamtimizer/logs/`.

## Getting a good result

- Cap the game at *refresh rate ÷ multiplier* (144 Hz at 2x is 72 fps): **Frame cap → Auto**.
- Have at least ~40 fps before frame generation. GPU-bound? Lower flow scale or use performance mode first; the
  Benchmark page shows the cost on your GPU.
- Turn off the game's own frame generation (DLSS FG, FSR FG). Upscaling in the game is fine, or use gamescope's.
- Native Linux OpenGL games aren't supported (lsfg-vk is Vulkan-only). 32-bit games: try WoW64 mode.

## Download

From [GitHub Releases](https://github.com/CyrixJD115/Steamtimizer/releases/latest):

| | File | |
|---|---|---|
| **Linux** (supported) | `Steamtimizer-<version>-x86_64.AppImage` | Any desktop distro and Steam Deck. Make it executable (`chmod +x`, or Properties > "Allow executing"), then run it. Keep it in one place once a game uses the launcher (the launcher calls the AppImage; after moving it, open it once and click "Add to Steam" again). |
| Windows (**experimental**) | `Steamtimizer-<version>-windows-x64-EXPERIMENTAL.exe` | Portable. Starts and lists your Steam games, but frame generation (lsfg-vk, OpenFG, FrameFlux) and the launcher are Linux-only. For frame generation on Windows, use the Lossless Scaling app's own profiles. |

Releases are built by GitHub Actions from a version tag (`tools/release.py prepare <version> --commit`, then push the tag),
with notes from [CHANGELOG.md](CHANGELOG.md) and SHA256SUMS. `app/packaging/make-appimage.sh` builds the AppImage locally.

## Build and install

```sh
cargo build --release --manifest-path app/Cargo.toml
app/target/release/steamtimizer            # the window
```

For your user (puts `steamtimizer` in `~/.cargo/bin`, and the menu entry and icon in your app launcher):

```sh
cargo install --path app/steamtimizer
install -Dm644 assets/steamtimizer.desktop ~/.local/share/applications/steamtimizer.desktop
install -Dm644 assets/steamtimizer-icon.png ~/.local/share/icons/hicolor/512x512/apps/steamtimizer.png
```

Open the window once after installing or moving the binary: it points the launcher script at it.

### Command line

```sh
steamtimizer status                          # lsfg-vk, Lossless Scaling branch, display, GPUs, tools
steamtimizer list                            # games and their frame generation
steamtimizer on palworld --preset balanced   # by name or App ID
steamtimizer on 1623730 --mult 3 --flow 0.75 --perf true
steamtimizer engines                         # OpenFG / FrameFlux: installed or not
steamtimizer install frameflux               # one-click install (or update); `install openfg` builds from source
steamtimizer on palworld --engine openfg --mult 3   # use OpenFG for this game (through the launcher)
steamtimizer on palworld --engine lsfg-vk    # back to lsfg-vk
steamtimizer uninstall openfg
steamtimizer on palworld --mult 1            # pause (live)
steamtimizer off palworld
steamtimizer launcher palworld show          # the launch-options line; `on` / `off` edit Steam (closed)
steamtimizer log palworld                    # the last start: command, and whether lsfg-vk loaded
steamtimizer mangohud palworld --mode all    # MangoHud counting generated frames: prints the Steam launch options
steamtimizer bench --res 2560x1440 --mult 3  # lsfg-vk speed on the discrete GPU
steamtimizer --config /tmp/test.toml list    # work on another lsfg-vk config
```

## Layout

```
app/core/src/       steamtimizer-core
  steam.rs vdf.rs     Steam libraries, manifests, covers, running games
  lsfg.rs             lsfg-vk config editing, validation, backups
  launch.rs           per-game launch settings (games.toml), the frame-generation engine, and the command they produce
  fglayers.rs         one-click install of OpenFG and FrameFlux (shared with Arktimizer: keep the two copies identical)
  steamcfg.rs         the launcher script and Steam's launch options (localconfig.vdf)
  mangohud.rs         per-game MangoHud config, the layer order that counts generated frames, the Steam line
  detect.rs bench.rs  machine detection (display, GPUs, tools) and lsfg-vk-cli benchmark
  diag.rs             launch records and lsfg-vk log reading
app/steamtimizer/   the binary: CLI (cli.rs), the launcher entry (run.rs), the iced window (gui/)
app/packaging/      make-appimage.sh, the Windows icon
.github/workflows/  CI (clippy, tests, AppImage, Windows build) and Release (a version tag publishes a GitHub release)
tools/release.py    version bump, CHANGELOG sections, release notes
```

`cargo test` runs the config, launch-plan and VDF tests; none of them touch your real files.

## License

GPL-3.0-only. lsfg-vk, Lossless Scaling, OpenFG, FrameFlux, gamescope and MangoHud are separate projects under their own
licenses and aren't included; OpenFG and FrameFlux are downloaded from their own GitHub projects when you install them.
