---
name: verify-zpad
description: Drive the live Z Pad GPUI desktop app interactively via a persistent gpui-kit driver session to inspect Direct3D 11 screenshots, click, type, scroll, resize, fix UI, and re-verify. Use after UI, theme, layout, editor, preview, palette, or chrome changes, or when debugging live visual or interaction bugs.
---

# Verify Z Pad Live

Interactive, persistent live session over `gpui-kit`'s in-process `driver` (Direct3D 11 `render_to_image` + real GPUI input), driven turn by turn with [`zpad.ps1`](zpad.ps1).

For the full driver command grammar, selectors, PowerShell quoting rules, and gotchas, read [`PROTOCOL.md`](PROTOCOL.md).

On headless Linux or remote VMs without Windows D3D11, use [`verify-zpad-linux`](../verify-zpad-linux/SKILL.md).

## Steps

1. **Build & start session**
   - Build the instrumented debug binary:
     ```powershell
     cargo build -p zpad-app --features driver
     ```
   - Start a persistent live window (pass `-File <fixture.md>` when checking code blocks, tables, task lists, or scrolling):
     - In an agent tool that tears down child processes when a command returns, launch `serve` as a daemon (`IsDaemon: true`):
       ```powershell
       & .agents\skills\verify-zpad\zpad.ps1 serve -File <fixture.md> -Size 1160x740
       ```
     - In a normal shell or single-command script, use `start`:
       ```powershell
       & .agents\skills\verify-zpad\zpad.ps1 start -File <fixture.md> -Size 1160x740
       ```
   - Stop any stale `z-pad` instance first if launch reports one running (`zpad.ps1 stop`).
   - Done when `zpad.ps1 status` prints `PID=<id>` and `"ok":true`.

2. **Drive & inspect interactively**
   - Poke the same running window one step at a time:
     ```powershell
     & .agents\skills\verify-zpad\zpad.ps1 find id:tb-theme
     & .agents\skills\verify-zpad\zpad.ps1 click id:tb-theme
     & .agents\skills\verify-zpad\zpad.ps1 cmd "scroll 500 350 0 -420 pixel"
     & .agents\skills\verify-zpad\zpad.ps1 key ctrl-k
     & .agents\skills\verify-zpad\zpad.ps1 shot <out.png>
     ```
   - Use `batch` only for repeating an already-known regression sweep.
   - Open every PNG with `read_file` right after capture before choosing the next action or edit.
   - Check: full viewport editor height, chrome/border separation, no clipped text or tabs, clean focus rings, status bar counters/dirty dot updates, Dark and Light legibility, narrow window (`resize 560 440`) wrap with zero overlap.
   - Done when every affected surface has a fresh inspected PNG and every visible defect is listed concretely.

3. **Fix, restart & re-verify**
   - Edit source for the defects found, stop the session (`zpad.ps1 stop`), rebuild `cargo build -p zpad-app --features driver`, then relaunch (`serve` as daemon, or `restart` in a normal shell).
   - Re-drive and re-inspect the affected states until every defect clears with zero regressions.
   - Always close the live session when finished: `zpad.ps1 stop`.
   - Done when fresh PNGs confirm every fix and `zpad.ps1 status` reports `"running":false`.

4. **Gate & release build**
   - Run after final source edits:
     ```powershell
     cargo clippy --workspace --all-targets -- -D warnings; if ($LASTEXITCODE -eq 0) { cargo test --workspace }; if ($LASTEXITCODE -eq 0) { cargo build --release -p zpad-app }
     ```
   - Release builds omit `--features driver` so production `target\release\z-pad.exe` stays free of driver control.
   - Done when clippy reports 0 warnings, all workspace tests pass, and `target\release\z-pad.exe` builds clean.
