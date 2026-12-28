---
name: verify-zpad
description: Drive the live Z Pad GPUI desktop app via gpui-kit's in-process driver to capture Direct3D 11 screenshots and inject clicks, keys, typing, scrolls, and resizes. Use after UI, theme, layout, editor, preview, palette, or chrome changes, or when debugging live visual or interaction bugs.
---

# Verify Z Pad Live

Tight live verification loop using `gpui-kit`'s in-process `driver` feature (Direct3D 11 `render_to_image` + real GPUI input dispatch).

For the full driver command grammar, selectors, and protocol gotchas, read [`PROTOCOL.md`](PROTOCOL.md).

## Steps

1. **Preflight & build**
   - Check for a running `z-pad` process: `Get-Process -Name "z-pad" -ErrorAction SilentlyContinue`. Z Pad's single-instance mutex forwards and exits immediately if another instance holds it — stop or close any stale test instance before launching.
   - Build the instrumented debug binary:
     ```powershell
     cargo build -p zpad-app --features driver
     ```
   - Done when no conflicting process runs and `target\debug\z-pad.exe` builds with exit code 0.

2. **Launch & drive**
   - Launch `target\debug\z-pad.exe` with `GPUI_KIT_DRIVER=socket:C:\tmp\zpad-driver.sock` and `GPUI_KIT_DRIVER_SIZE=1160x740` (pass a fixture `.md` path as arg when testing code blocks, tables, task lists, or scrolling).
   - Send commands through [`drive.ps1`](drive.ps1) with `frame 2` or `frame 3` before every `screenshot <path.png>`.
   - Always finish every run with `quit` (and kill the process only if it outlives the grace wait).
   - Cover the surfaces touched by the change — default sweep: dark editor, scrolled long file, `ctrl-f` find bar, `ctrl-m` preview (plus task checkbox click), `ctrl-k` palette + `down` navigation, `f2` rename modal, light theme (`click id:tb-theme`), and narrow window (`resize 560 440`).
   - Done when every driver command returns `"ok":true` and every planned PNG exists on disk.

3. **Inspect every PNG**
   - Open every captured PNG with `read_file` and inspect pixels directly.
   - Verify: editor fills full viewport height, chrome/borders separate titlebar/tabbar/editor/status bar, no clipped text or tabs, focus rings clean, status bar counters/dirty dot update after edits, Dark and Light themes both legible, narrow window wraps cleanly without overlap.
   - Done when every captured PNG is opened and every visible defect is listed concretely.

4. **Fix & re-capture**
   - Patch each defect in source, rebuild `--features driver`, and re-run the affected captures until every defect clears in fresh PNGs.
   - Done when the latest PNGs confirm every fix with zero regressions across the affected states.

5. **Gate & release build**
   - Run after final source edits:
     ```powershell
     cargo clippy --workspace --all-targets -- -D warnings; if ($LASTEXITCODE -eq 0) { cargo test --workspace }; if ($LASTEXITCODE -eq 0) { cargo build --release -p zpad-app }
     ```
   - Release builds omit `--features driver` so production `target\release\z-pad.exe` stays free of driver control.
   - Done when clippy reports 0 warnings, all workspace tests pass, and `target\release\z-pad.exe` builds clean.
