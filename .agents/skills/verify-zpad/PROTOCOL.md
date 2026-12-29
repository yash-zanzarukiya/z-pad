# Z Pad Driver Protocol Reference

Reference for `gpui-kit 1.2.0`'s in-process driver controlled through [`zpad.ps1`](zpad.ps1).

## Session Actions (`zpad.ps1`)

| Action | Example | Effect |
| :--- | :--- | :--- |
| `serve` | `zpad.ps1 serve -File a.md -Size 1160x740` | Run driver-enabled `z-pad.exe` in foreground (pair with `IsDaemon: true` in agent shells that kill children on command exit) |
| `start` | `zpad.ps1 start -File a.md -Size 1160x740` | Launch debug `z-pad.exe` with driver pipe and verify `windows` (normal shells / same-script sessions) |
| `status` | `zpad.ps1 status` | Print running PID and `windows` JSON (or `"running":false`) |
| `shot` | `zpad.ps1 shot C:\...\out.png -Frames 3` | Advance `Frames` frames and capture D3D11 PNG |
| `cmd` | `zpad.ps1 cmd "scroll 500 350 0 -420 pixel"` | Send one raw command string (safe for negative args) |
| `batch` | `zpad.ps1 batch "key ctrl-m" "frame 3" "screenshot C:\...\p.png"` | Send several commands in one pipe connection |
| `restart` | `zpad.ps1 restart -File a.md` | `stop` then `start` after rebuilding |
| `stop` | `zpad.ps1 stop` | Send `quit` (force-stops only after 2.5s) |
| `<raw>` | `zpad.ps1 click id:tb-theme` / `zpad.ps1 key ctrl-k` | Direct pass-through for any single command without negative numbers |

## Transport & Gotchas

- **Background survival:** Shells that wrap commands in a Windows Job Object kill `Start-Process` children when the command finishes. Use `zpad.ps1 serve` with `IsDaemon: true` so the same `z-pad.exe` PID stays live across turns.
- **Note on `shot` output:** `zpad.ps1 shot` outputs both the `frame` and `screenshot` JSON lines; the last line holds the PNG path and dimensions.
- **Reconnect per call:** `gpui-kit`'s Windows pipe calls `DisconnectNamedPipe` after each client closes, so every `zpad.ps1` invocation talks to the exact same live window without restarting it.
- **Windows pipe mapping:** `GPUI_KIT_DRIVER=socket:C:\tmp\zpad-driver.sock` maps `\` to `/` -> `\\.\pipe\C:/tmp/zpad-driver.sock` (current user SID only).
- **PowerShell negative numbers:** Always wrap commands containing negative deltas (e.g., `-420`) in `zpad.ps1 cmd "scroll 500 350 0 -420 pixel"` so PowerShell does not parse `-420` as a switch.
- **Debug-only gate:** `driver` requires `cargo build -p zpad-app --features driver`. Normal release builds ignore `GPUI_KIT_DRIVER`.
- **Settle frames:** `zpad.ps1 shot` already sends `frame 3` before `screenshot`. Inside `batch`, send `frame 2` or `frame 3` after input before `screenshot`.
- **No literal newlines in `type`:** Protocol is one command per line. Send `key enter` between lines.
- **Theme cycle order:** `Settings.theme` cycles `System -> Dark -> Light -> System`. Read the status bar chip to confirm active mode.
- **Scratch output:** Store temporary fixtures and PNGs outside the repo (e.g., conversation scratch directory).

## Raw Driver Commands

| Command | Example | Purpose |
| :--- | :--- | :--- |
| `windows` | `windows` | List open windows and logical size |
| `find` | `find id:tb-theme` | Query element bounds/info (`id:`, `label:`, `role:`, `within=`, `nth=`) |
| `click` | `click id:tb-theme` or `click 220 205` | Left-click element or logical `(x, y)` |
| `down` / `up` | `down 100 100` | Press / release pointer button |
| `drag` | `drag 100 50 to 300 50` | Drag across elements or pixels |
| `scroll` | `scroll 500 350 0 -420 pixel` | Scroll wheel (`pixel` or `line`) |
| `key` | `key ctrl-k`, `key down`, `key escape` | Dispatch key chords |
| `type` | `type hello world` | Type single-line text (optional `delay=10`) |
| `frame` | `frame 3` | Advance N rendered frames |
| `resize` | `resize 560 440` | Resize window to logical `W H` |
| `appearance` | `appearance dark` | Simulate OS appearance (`light` / `dark`) |
| `screenshot` | `screenshot C:\...\shot.png` | Capture D3D11 PNG (`.png` required) |
| `record` | `record start out.mp4 fps=30` / `record stop` | Record `.mp4` or `.gif` |
| `wait` | `wait 250` | Wait N milliseconds |
| `quit` | `quit` | Cleanly exit app |

## Stable Z Pad Element IDs

- Title bar buttons: `tb-open`, `tb-notes`, `tb-theme`, `tb-cmd`
- Tab bar / actions: `zpad-tab-bar`, `tab-new`
- Status bar chips: `sb-mode`, `sb-wrap`, `sb-enc`, `sb-eol`, `sb-lang`, `sb-theme`
- Rename modal: `rename-modal`, `rm-cancel`, `rm-save`
- Palette list: `palette-list`
