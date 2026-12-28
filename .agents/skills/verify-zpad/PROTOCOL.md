# Z Pad Driver Protocol Reference

Reference for `gpui-kit 1.2.0`'s in-process driver used by [`drive.ps1`](drive.ps1).

## Transport & Gotchas

- **Windows named pipe mapping:** `GPUI_KIT_DRIVER=socket:C:\tmp\zpad-driver.sock` maps internally by replacing `\` with `/` -> `\\.\pipe\C:/tmp/zpad-driver.sock`. Only the current user's SID can open it.
- **Debug-only gate:** `driver` is enabled by `cargo build -p zpad-app --features driver`. Normal release builds ignore `GPUI_KIT_DRIVER` (`driver-in-release` is intentionally off).
- **Settle frames before capture:** Send `frame 2` or `frame 3` after state changes (`click`, `key`, `scroll`, `resize`, `type`) before `screenshot <path.png>` so layout and D3D11 paint settle.
- **No literal newlines in `type`:** The protocol is one command per line. Literal `\n` splits into bogus commands. Send `key enter` between lines.
- **Theme cycle order:** `Settings.theme` cycles `System -> Dark -> Light -> System`. Check the status bar chip label to know which mode is active after `click id:tb-theme`.
- **Single-instance mutex:** Pass your test fixture path directly via `-ArgumentList` on launch; Z Pad creates a tab for it while keeping previously saved tabs open.
- **Output directory:** Put temporary fixtures and PNGs in conversation scratch space (never commit screenshots or test notes into the repo).

## Key Commands

| Command | Example | Purpose |
| :--- | :--- | :--- |
| `windows` | `windows` | List open windows and logical size |
| `find` | `find id:tb-theme` | Query element bounds/info |
| `click` | `click id:tb-theme` or `click 220 205` | Left-click element or logical `(x, y)` |
| `down` / `up` | `down 100 100` | Press / release pointer button |
| `drag` | `drag 100 50 to 300 50` | Drag across elements or pixels |
| `scroll` | `scroll 500 350 0 -420 pixel` | Scroll wheel (`pixel` or `line`) |
| `key` | `key ctrl-k`, `key down`, `key escape` | Dispatch key chords |
| `type` | `type hello world` | Type text (single line; optional `delay=10`) |
| `frame` | `frame 3` | Advance N rendered frames |
| `resize` | `resize 560 440` | Resize window to logical `W H` |
| `appearance` | `appearance dark` | Switch simulated OS appearance (`light`/`dark`) |
| `screenshot` | `screenshot C:\...\shot.png` | Capture D3D11 PNG (`.png` required) |
| `record` | `record start out.mp4 fps=30` / `record stop` | Record `.mp4` or `.gif` |
| `wait` | `wait 250` | Wait N milliseconds |
| `quit` | `quit` | Cleanly exit app |

Selectors: `id:<id>`, `label:<text>`, `role:<role>`, optional `within=<id>` and `nth=<0-based>`.

## Minimal Launch Pattern

```powershell
$out = "<scratch-dir>"
$env:GPUI_KIT_DRIVER = "socket:C:\tmp\zpad-driver.sock"
$env:GPUI_KIT_DRIVER_SIZE = "1160x740"
$p = Start-Process -FilePath "D:\yashpz\GPUI\z-pad\target\debug\z-pad.exe" `
    -ArgumentList "$out\fixture.md" -PassThru
Start-Sleep -Milliseconds 1500
& "D:\yashpz\GPUI\z-pad\.agents\skills\verify-zpad\drive.ps1" -Commands @(
    "windows",
    "frame 3",
    "screenshot $out\editor.png",
    "quit"
)
Start-Sleep -Milliseconds 500
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
```

## Stable Z Pad Element IDs

- Title bar buttons: `tb-open`, `tb-notes`, `tb-theme`, `tb-cmd`
- Tab bar / actions: `zpad-tab-bar`, `tab-new`
- Status bar chips: `sb-mode`, `sb-wrap`, `sb-enc`, `sb-eol`, `sb-lang`, `sb-theme`
- Rename modal: `rename-modal`, `rm-cancel`, `rm-save`
- Palette list: `palette-list`
