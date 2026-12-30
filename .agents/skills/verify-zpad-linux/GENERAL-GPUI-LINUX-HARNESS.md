# General GPUI Headless Linux Live-Verification Harness

Reusable blueprint for giving any coding agent **live, interactive visual verification** of a Rust `gpui` / `gpui-kit` desktop app on a headless Linux VM — from scratch, with zero physical GPU or Windows PC required.

Reference implementation: [`zpad.sh`](zpad.sh) in this directory.

## Environment & Output Preferences

When working with this user in a remote Antigravity session, honor these constraints and preferences:

- **Runtime:** Headless Ubuntu 24.04 Linux VM (`x86_64`), operated from the **Antigravity mobile app** with no physical PC access, no interactive browser login takeover, and no user-reachable `localhost` server.
- **Git workflow:** Work on a feature branch and push/PR rather than pushing straight to `main`. Keep diffs minimal and Windows/macOS release builds untouched.
- **Visual sign-off (preferred format):** Always deliver a standalone **`live_verification_gallery.md`** artifact using a GFM `carousel` block embedding the final PNGs stored inside the conversation artifact directory (template at the bottom of this file).
- **Response style:** Concise, scannable, mobile-friendly summaries with clickable file links and a clear checklist of what was verified vs. what still needs native OS verification.
- **Parity honesty:** Explicitly separate cross-platform surfaces verified on Linux (layout, themes, typography, input, overlays, resizing, editor/preview state) from OS-specific surfaces needing native Windows/macOS sign-off (D3D11/Metal shaders, DWM/Mica or native titlebar chrome, tray icons, native spell check, IPC pipes, PowerShell/AppleScript helpers).

## Architecture

Three thin layers give a *tight* interactive loop (~15s for a full multi-state sweep):

```text
Xvfb (:105, 1920x1080x24)
  └── GPUI app built with --features driver (+ Linux x11 backend)
        ├── Render plane:  WGPU -> Mesa lavapipe (CPU Vulkan) -> X11 window
        ├── Control plane: GPUI_KIT_DRIVER=socket:/tmp/<app>-driver.sock (input, find, resize, appearance, frame)
        └── Capture plane: scrot -> libX11 exact window bounds crop -> PNG
```

## Setup from Scratch

### 1. Install Linux graphics & build dependencies

```bash
sudo apt-get update -qq
sudo apt-get install -y -qq \
  mesa-vulkan-drivers libvulkan-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev \
  libxcb-xkb-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxcb-randr0-dev libxcb-image0-dev libxcb-icccm4-dev libxcb-keysyms1-dev libxcb-util-dev \
  libzstd-dev libsqlite3-dev \
  xvfb scrot imagemagick python3 socat
```

Verify the software Vulkan ICD exists:

```bash
ls -la /usr/share/vulkan/icd.d/lvp_icd.json
```

**Done when** `lvp_icd.json`, `Xvfb`, `scrot`, `convert`, `identify`, and `python3` are all present.

### 2. Wire Cargo for Linux X11 + `driver` without affecting other OSes

In the binary crate's `Cargo.toml`:

```toml
[features]
driver = ["gpui-kit/driver"]

# Required when workspace Cargo.toml sets default-features = false on gpui-kit.
# Scoped to Linux so Windows and macOS dependency graphs stay untouched.
[target.'cfg(target_os = "linux")'.dependencies]
gpui-kit = { workspace = true, features = ["x11"] }
```

Ensure non-Windows compilation stays healthy:
- Guard OS-specific calls (tray, DWM, Win32 pipes, spell check, macOS AppKit) behind `#[cfg(target_os = "...")]` with lightweight `#[cfg(not(...))]` stubs in a platform crate.
- Guard Windows resource compilation in `build.rs` with an early return when `CARGO_CFG_TARGET_OS != "windows"`.
- Embed UI/editor fonts with `rust-embed` (or bundle them in assets) so Linux typography and wrapping match production closely.
- Keep `--features driver` out of release builds so shipped binaries never expose socket control.

**Done when** `cargo build -p <app> --features driver` succeeds on Linux with zero code changes needed for Windows/macOS.

### 3. Smoke-test the driver socket & X11 window

Run on an isolated display (avoids colliding with any pre-existing `:99` `Xvfb`):

```bash
Xvfb :105 -screen 0 1920x1080x24 -ac +extension GLX +render -noreset >/tmp/app-xvfb.log 2>&1 &
XVFB_PID=$!
sleep 0.5

DISPLAY=:105 \
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
WGPU_BACKEND=vulkan \
GPUI_KIT_DRIVER=socket:/tmp/app-driver.sock \
GPUI_KIT_DRIVER_SIZE=1160x740 \
./target/debug/<app> >/tmp/app-linux.log 2>&1 &
APP_PID=$!

# Verify the driver socket reports a visible X11 window
printf 'windows\nfind role:button\nquit\n' | socat - UNIX-CONNECT:/tmp/app-driver.sock
kill "$APP_PID" "$XVFB_PID" 2>/dev/null || true
```

**Done when** `windows` returns `"visible":true` with the requested logical size (`1160.0 x 740.0`) and `find role:button` lists real UI controls.

### 4. Wrap in a reusable companion script

Copy [`zpad.sh`](zpad.sh) and adjust only the default `EXE`, `SOCK`, and `DISPLAY_NUM` variables. Keep the same command contract:

| Command | Purpose |
| :--- | :--- |
| `start [-f <file>] [-s WxH]` | Launch isolated `Xvfb` + instrumented app and wait for `windows` |
| `status` | Print `PID`, `DISPLAY`, and `windows` JSON (or `"running":false`) |
| `shot <out.png> [-n frames]` | Send `frame N`, sleep briefly, capture via `scrot`, exact-crop via `libX11` |
| `cmd "<raw>"` / `batch "..."` | Send one or more raw `gpui_kit::driver` commands over the Unix socket |
| `<raw> [args...]` | Direct pass-through (`key ctrl-k`, `click id:foo`, `resize 560 440`, `appearance dark`) |
| `restart [-f <file>] [-s WxH]` | `stop` then `start` after rebuilding |
| `stop` | Send `quit`, force-stop after 2.5s, remove socket, stop owned `Xvfb` |

**Done when** a multi-state sweep (`start` → light → dark → resize → overlay → `shot` → `stop` → `status`) produces exact-dimension PNGs (`1160x740`, `560x440`) and finishes with `"running":false`.

## Gotchas (What Config Never Confesses)

- **Silent headless fallback:** `gpui-kit` enables `x11` in its *default* features. If your workspace sets `default-features = false` without re-enabling `"x11"` on Linux, `gpui_platform_linux` compiles without X11 and falls back to a headless window (`"visible":false`, blank `Xvfb` captures).
- **Missing `render_to_image` on Linux:** Official `gpui 0.3.0` Linux backend returns `screenshot failed: render_to_image not implemented for this platform`. Capture from the X11 display via `scrot` instead of relying on the driver's `screenshot` command.
- **Pure-black Dark mode clipping:** `convert -trim` eats pure `#000000` dark-mode titlebars and borders against `Xvfb`'s black root window. Query exact window coordinates (`XQueryTree` + `XGetWindowAttributes`) via `ctypes` + `libX11.so.6` and crop to `${w}x${h}+${x}+${y}`.
- **64-bit `ctypes` pointer truncation:** Declare explicit `argtypes` and `restype` for every `libX11` call (`XOpenDisplay`, `XDefaultRootWindow`, `XQueryTree`, `XGetWindowAttributes`, `XFree`, `XCloseDisplay`), otherwise `XQueryTree` silently fails on `x86_64`.
- **Cold-build timeouts:** Workspaces with `[profile.dev.package."*"] opt-level = 2` compile dependencies slowly the first time. If a command times out, re-run `cargo build -p <app> --features driver` to resume directly from the cached `target/debug` artifacts; incremental rebuilds afterward are fast.
- **Software Vulkan flush lag:** Send `frame 3` over the driver socket and wait `~0.25s` before `scrot` so `lavapipe` finishes presenting the updated frame to `Xvfb`.
- **Isolated display:** Remote devbox environments often run a system `Xvfb` on `:99`. Launch the harness on a dedicated display (default `:105`).
- **Missing accessibility IDs:** Some controls may lack `id:` selectors. Fall back to `find role:button`, keyboard shortcuts (`key ctrl-m`, `key ctrl-k`), and `appearance dark|light` to drive states reliably.

## Verification Gallery Artifact Template

Save final PNGs under the conversation artifact directory (`<artifact-dir>/scratch/`) and publish `<artifact-dir>/live_verification_gallery.md` with `UserFacing: true`, `RequestFeedback: false`:

`````markdown
# <App Name> Live Linux Verification Gallery

Captured interactively on headless Linux via `Xvfb` + Mesa **lavapipe** + `gpui_kit::driver` (`scrot` + exact `libX11` crop).

````carousel
![Light Editor — 1160x740](/abs/path/to/artifact-dir/scratch/01-editor-light.png)
<!-- slide -->
![Dark Editor — 1160x740](/abs/path/to/artifact-dir/scratch/02-editor-dark.png)
<!-- slide -->
![Narrow Window — 560x440](/abs/path/to/artifact-dir/scratch/03-narrow-dark.png)
<!-- slide -->
![Command Palette — Ctrl+K](/abs/path/to/artifact-dir/scratch/04-palette.png)
````

> [!NOTE]
> Call out any visual defects spotted or Windows/macOS-only surfaces still pending native verification.
`````
