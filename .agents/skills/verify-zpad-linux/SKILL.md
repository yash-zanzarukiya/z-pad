---
name: verify-zpad-linux
description: Verify Z Pad live on headless Linux via Xvfb, Mesa lavapipe, and zpad.sh to inspect exact-cropped X11 screenshots, drive input, fix UI, and publish a verification gallery artifact. Use on Linux or remote VMs without Windows D3D11 after UI, theme, layout, editor, preview, palette, or chrome changes, or when debugging live visual or interaction bugs.
---

# Verify Z Pad Live (Linux)

Headless Linux live loop over `gpui-kit`'s Unix-socket `driver` (WGPU on Mesa `lavapipe` inside isolated `Xvfb :105`) driven turn by turn with [`zpad.sh`](zpad.sh). Screenshots capture from X11 via `scrot` and crop to exact window geometry through `libX11`.

- Raw driver grammar and element selectors: [`PROTOCOL.md`](../verify-zpad/PROTOCOL.md).
- Reusable setup guide for any new GPUI app (plus environment and output preferences): [`GENERAL-GPUI-LINUX-HARNESS.md`](GENERAL-GPUI-LINUX-HARNESS.md).
- Native Windows D3D11 verification: [`verify-zpad`](../verify-zpad/SKILL.md).

## Steps

1. **Check prerequisites & build**
   - Confirm `/usr/share/vulkan/icd.d/lvp_icd.json`, `Xvfb`, `scrot`, `convert`, and `python3` exist; if any are missing, install them using [`GENERAL-GPUI-LINUX-HARNESS.md`](GENERAL-GPUI-LINUX-HARNESS.md).
   - Build the instrumented debug binary:
     ```bash
     cargo build -p zpad-app --features driver
     ```
   - `crates/zpad-app/Cargo.toml` enables `gpui-kit/x11` under `[target.'cfg(target_os = "linux")'.dependencies]` so Windows builds stay untouched.
   - Done when `target/debug/z-pad` builds clean and `lvp_icd.json` is present.

2. **Start, drive & inspect interactively**
   - Launch on an isolated display with a fixture file stored in the conversation scratch directory:
     ```bash
     .agents/skills/verify-zpad-linux/zpad.sh start -f <scratch>/fixture.md -s 1160x740
     .agents/skills/verify-zpad-linux/zpad.sh status
     ```
   - Done when `status` prints `PID=<id> DISPLAY=:105` and `"visible":true`.
   - Drive one state at a time and capture a settled screenshot after each change:
     ```bash
     .agents/skills/verify-zpad-linux/zpad.sh shot <scratch>/01-editor-light.png
     .agents/skills/verify-zpad-linux/zpad.sh key ctrl-m
     .agents/skills/verify-zpad-linux/zpad.sh shot <scratch>/02-preview-light.png
     .agents/skills/verify-zpad-linux/zpad.sh appearance dark
     .agents/skills/verify-zpad-linux/zpad.sh shot <scratch>/03-preview-dark.png
     .agents/skills/verify-zpad-linux/zpad.sh key ctrl-m
     .agents/skills/verify-zpad-linux/zpad.sh shot <scratch>/04-editor-dark.png
     .agents/skills/verify-zpad-linux/zpad.sh resize 560 440
     .agents/skills/verify-zpad-linux/zpad.sh shot <scratch>/05-narrow-dark.png
     .agents/skills/verify-zpad-linux/zpad.sh key ctrl-k
     .agents/skills/verify-zpad-linux/zpad.sh shot <scratch>/06-palette.png
     ```
   - Inspect every PNG immediately after capture before choosing the next action or edit.
   - Verify: exact reported dimensions (`1160x740` / `560x440`), full viewport height, chrome/border separation, no clipped text or tabs, focus rings, status bar counters, Light and pure-black Dark legibility, and narrow wrap with zero overlap.
   - Done when every affected surface has a fresh inspected PNG and every visible defect is listed concretely.

3. **Fix, restart & stop**
   - Edit source for each defect, rebuild `cargo build -p zpad-app --features driver`, then run `zpad.sh restart -f <scratch>/fixture.md -s 1160x740`.
   - Re-drive and re-inspect affected states until every defect clears with zero regressions.
   - Close the session cleanly:
     ```bash
     .agents/skills/verify-zpad-linux/zpad.sh stop
     .agents/skills/verify-zpad-linux/zpad.sh status
     ```
   - Done when fresh PNGs confirm every fix and `status` prints `"running":false`.

4. **Publish gallery artifact & parity note**
   - Save final PNGs inside the conversation artifact directory and create a standalone `live_verification_gallery.md` artifact using a GFM `carousel` block (format in [`GENERAL-GPUI-LINUX-HARNESS.md`](GENERAL-GPUI-LINUX-HARNESS.md)).
   - Return a concise, mobile-skimmable summary pointing to the gallery artifact, and note any concrete visual defects spotted via a `> [!NOTE]` callout.
   - Flag Windows-only surfaces pending native sign-off: Direct3D 11 rendering, Win32 DWM/Mica chrome, system tray, native spell check, single-instance named pipe, and `zpad.ps1`.
   - Release builds omit `--features driver` so production binaries stay free of socket control.
   - Done when `live_verification_gallery.md` renders every final state and Windows-only parity items are listed.

## Linux Gotchas

- **`render_to_image` gap:** Official `gpui 0.3.0` on Linux returns `render_to_image not implemented for this platform`. Always capture with `zpad.sh shot` (`scrot` + `libX11` crop).
- **Pure-black Dark mode:** `zpad.sh` queries exact X11 window bounds via `libX11` (`ctypes`) instead of color-based trimming so `#000000` titlebars keep every top pixel intact.
- **Isolated display:** Default `ZPAD_DISPLAY=:105` keeps any system `:99` `Xvfb` untouched. Override via `ZPAD_DISPLAY` if `:105` is busy.
- **Element selectors:** Some titlebar buttons lack accessibility IDs on Linux; inspect `find role:button` or drive via key chords (`ctrl-m`, `ctrl-k`) and `appearance dark|light`.
