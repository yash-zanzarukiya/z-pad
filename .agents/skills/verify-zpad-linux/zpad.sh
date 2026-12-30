#!/usr/bin/env bash
set -euo pipefail

# Linux companion to zpad.ps1 for interactive live verification of Z Pad
# under Xvfb + Mesa lavapipe (software Vulkan) + gpui_kit::driver Unix socket.
#
# Usage:
#   zpad.sh start   [-f fixture.md] [-s 1160x740]
#   zpad.sh stop
#   zpad.sh restart [-f fixture.md] [-s 1160x740]
#   zpad.sh status
#   zpad.sh shot    <out.png> [-n frames]
#   zpad.sh cmd     "<raw driver command>"
#   zpad.sh batch   "<cmd1>" "<cmd2>" ...
#   zpad.sh <raw>   [args...]

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

EXE="${ZPAD_EXE:-$REPO_ROOT/target/debug/z-pad}"
SOCK="${ZPAD_SOCK:-/tmp/zpad-driver.sock}"
DISPLAY_NUM="${ZPAD_DISPLAY:-:105}"
SCREEN_SIZE="${ZPAD_SCREEN:-1920x1080x24}"
DEFAULT_SIZE="1160x740"
DEFAULT_FRAMES=3
TIMEOUT_SEC="${ZPAD_TIMEOUT:-15}"
VK_ICD="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"

PID_FILE="${ZPAD_PID_FILE:-/tmp/zpad-driver.pid}"
XVFB_PID_FILE="${ZPAD_XVFB_PID_FILE:-/tmp/zpad-xvfb.pid}"
APP_LOG="${ZPAD_LOG:-/tmp/zpad-linux.log}"
XVFB_LOG="${ZPAD_XVFB_LOG:-/tmp/zpad-xvfb.log}"

die() {
  echo "{\"ok\":false,\"error\":\"$*\"}" >&2
  exit 1
}

is_pid_running() {
  local pf="$1"
  [[ -f "$pf" ]] || return 1
  local pid
  pid="$(cat "$pf" 2>/dev/null || true)"
  [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null
}

send_cmds() {
  local timeout_s="$1"
  shift
  python3 - "$SOCK" "$timeout_s" "$@" <<'PY'
import socket, sys, time

sock_path = sys.argv[1]
timeout_s = float(sys.argv[2])
cmds = sys.argv[3:]

deadline = time.monotonic() + timeout_s
s = None
while time.monotonic() < deadline:
    try:
        c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        c.settimeout(timeout_s)
        c.connect(sock_path)
        s = c
        break
    except OSError:
        time.sleep(0.12)

if s is None:
    print(f'{{"ok":false,"error":"No running driver socket at {sock_path} (run: zpad.sh start)"}}')
    sys.exit(1)

had_err = False
try:
    f = s.makefile("rwb", buffering=0)
    for cmd in cmds:
        f.write((cmd + "\n").encode("utf-8"))
        line = f.readline().decode("utf-8", errors="replace").rstrip("\r\n")
        print(line)
        if '"ok":false' in line:
            had_err = True
finally:
    s.close()

sys.exit(1 if had_err else 0)
PY
}

capture_x11() {
  local out_path="$1"
  local tmp_raw
  tmp_raw="$(mktemp /tmp/zpad-raw-XXXXXX.png)"
  mkdir -p "$(dirname "$out_path")"

  # Let Xvfb + software Vulkan flush the settled frame.
  sleep 0.25
  DISPLAY="$DISPLAY_NUM" scrot -o "$tmp_raw"

  # Query exact X11 window geometry via libX11 so pure-black Dark mode titlebars
  # are never clipped by color-based trimming.
  local geom=""
  geom="$(python3 - "$DISPLAY_NUM" <<'PY' 2>/dev/null || true
import ctypes, sys

disp_name = sys.argv[1].encode("ascii")
lib = ctypes.CDLL("libX11.so.6")

class XWindowAttributes(ctypes.Structure):
    _fields_ = [
        ("x", ctypes.c_int), ("y", ctypes.c_int),
        ("width", ctypes.c_int), ("height", ctypes.c_int),
        ("border_width", ctypes.c_int), ("depth", ctypes.c_int),
        ("visual", ctypes.c_void_p), ("root", ctypes.c_ulong),
        ("c_class", ctypes.c_int), ("bit_gravity", ctypes.c_int),
        ("win_gravity", ctypes.c_int), ("backing_store", ctypes.c_int),
        ("backing_planes", ctypes.c_ulong), ("backing_pixel", ctypes.c_ulong),
        ("save_under", ctypes.c_int), ("colormap", ctypes.c_ulong),
        ("map_installed", ctypes.c_int), ("map_state", ctypes.c_int),
        ("all_event_masks", ctypes.c_long), ("your_event_mask", ctypes.c_long),
        ("do_not_propagate_mask", ctypes.c_long), ("override_redirect", ctypes.c_int),
        ("screen", ctypes.c_void_p),
    ]

lib.XOpenDisplay.argtypes = [ctypes.c_char_p]
lib.XOpenDisplay.restype = ctypes.c_void_p
lib.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
lib.XDefaultRootWindow.restype = ctypes.c_ulong
lib.XQueryTree.argtypes = [
    ctypes.c_void_p,
    ctypes.c_ulong,
    ctypes.POINTER(ctypes.c_ulong),
    ctypes.POINTER(ctypes.c_ulong),
    ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
    ctypes.POINTER(ctypes.c_uint),
]
lib.XGetWindowAttributes.argtypes = [
    ctypes.c_void_p,
    ctypes.c_ulong,
    ctypes.POINTER(XWindowAttributes),
]
lib.XFree.argtypes = [ctypes.c_void_p]
lib.XCloseDisplay.argtypes = [ctypes.c_void_p]
dpy = lib.XOpenDisplay(disp_name)
if not dpy:
    sys.exit(1)
try:
    root = lib.XDefaultRootWindow(dpy)
    r_root = ctypes.c_ulong()
    r_parent = ctypes.c_ulong()
    children = ctypes.POINTER(ctypes.c_ulong)()
    nchildren = ctypes.c_uint()
    if lib.XQueryTree(dpy, root, ctypes.byref(r_root), ctypes.byref(r_parent),
                      ctypes.byref(children), ctypes.byref(nchildren)) == 0:
        sys.exit(1)
    best = None
    best_area = 0
    for i in range(nchildren.value):
        win = children[i]
        attrs = XWindowAttributes()
        if lib.XGetWindowAttributes(dpy, win, ctypes.byref(attrs)):
            # IsViewable == 2
            if attrs.map_state == 2 and attrs.width >= 200 and attrs.height >= 200:
                area = attrs.width * attrs.height
                if area > best_area:
                    best_area = area
                    best = (attrs.width, attrs.height, attrs.x, attrs.y)
    if children:
        lib.XFree(children)
    if best:
        w, h, x, y = best
        print(f"{w}x{h}+{max(x, 0)}+{max(y, 0)}")
finally:
    lib.XCloseDisplay(dpy)
PY
)"

  if command -v convert >/dev/null 2>&1 && [[ -n "$geom" ]]; then
    convert "$tmp_raw" -crop "$geom" +repage "$out_path" 2>/dev/null || mv "$tmp_raw" "$out_path"
    rm -f "$tmp_raw"
  else
    mv "$tmp_raw" "$out_path"
  fi

  local dims=""
  if command -v identify >/dev/null 2>&1; then
    dims="$(identify -format '"width":%w,"height":%h' "$out_path" 2>/dev/null || echo "")"
  fi
  if [[ -n "$dims" ]]; then
    echo "{\"ok\":true,\"path\":\"$out_path\",$dims,\"backend\":\"xvfb-scrot\"}"
  else
    echo "{\"ok\":true,\"path\":\"$out_path\",\"backend\":\"xvfb-scrot\"}"
  fi
}

stop_session() {
  if is_pid_running "$PID_FILE"; then
    send_cmds 2 "quit" >/dev/null 2>&1 || true
    local pid
    pid="$(cat "$PID_FILE")"
    local i
    for i in $(seq 1 25); do
      if ! kill -0 "$pid" 2>/dev/null; then
        break
      fi
      sleep 0.1
    done
    if kill -0 "$pid" 2>/dev/null; then
      kill -9 "$pid" 2>/dev/null || true
    fi
  fi
  rm -f "$PID_FILE" "$SOCK"

  if is_pid_running "$XVFB_PID_FILE"; then
    kill "$(cat "$XVFB_PID_FILE")" 2>/dev/null || true
    sleep 0.15
  fi
  rm -f "$XVFB_PID_FILE"
  echo '{"ok":true,"status":"stopped"}'
}

start_session() {
  local file=""
  local win_size="$DEFAULT_SIZE"
  while [[ $# -gt 0 ]]; do
    case "$1" in
      -f|--file|-File) file="$2"; shift 2 ;;
      -s|--size|-Size) win_size="$2"; shift 2 ;;
      *) die "Unknown option for start: $1" ;;
    esac
  done

  if is_pid_running "$PID_FILE"; then
    die "z-pad is already running (PID $(cat "$PID_FILE")). Run 'zpad.sh stop' first."
  fi
  if [[ ! -x "$EXE" ]]; then
    die "Binary not found: $EXE (run: cargo build -p zpad-app --features driver)"
  fi
  if [[ ! -f "$VK_ICD" ]]; then
    die "Mesa lavapipe ICD not found at $VK_ICD (install mesa-vulkan-drivers)"
  fi

  local disp_id="${DISPLAY_NUM#:}"
  rm -f "$SOCK" "/tmp/.X${disp_id}-lock" "/tmp/.X11-unix/X${disp_id}" 2>/dev/null || true

  Xvfb "$DISPLAY_NUM" -screen 0 "$SCREEN_SIZE" -ac +extension GLX +render -noreset >"$XVFB_LOG" 2>&1 &
  echo $! > "$XVFB_PID_FILE"
  sleep 0.5

  local args=()
  if [[ -n "$file" ]]; then
    args+=("$(realpath "$file")")
  fi

  DISPLAY="$DISPLAY_NUM" \
  VK_ICD_FILENAMES="$VK_ICD" \
  WGPU_BACKEND=vulkan \
  GPUI_KIT_DRIVER="socket:$SOCK" \
  GPUI_KIT_DRIVER_SIZE="$win_size" \
  "$EXE" "${args[@]}" >"$APP_LOG" 2>&1 &
  local zpid=$!
  echo "$zpid" > "$PID_FILE"

  local reply
  if ! reply="$(send_cmds "$TIMEOUT_SEC" "windows")"; then
    stop_session >/dev/null 2>&1 || true
    echo "$reply" >&2
    exit 1
  fi
  echo "PID=$zpid DISPLAY=$DISPLAY_NUM $reply"
}

action="${1:-}"
[[ -n "$action" ]] || die "Usage: zpad.sh <start|stop|restart|status|shot|cmd|batch|driver-cmd>"
shift || true

case "${action,,}" in
  start)
    start_session "$@"
    ;;
  stop)
    stop_session
    ;;
  restart)
    stop_session >/dev/null
    start_session "$@"
    ;;
  status)
    if ! is_pid_running "$PID_FILE"; then
      echo '{"ok":true,"running":false}'
      exit 0
    fi
    reply="$(send_cmds 2 "windows")"
    echo "PID=$(cat "$PID_FILE") DISPLAY=$DISPLAY_NUM $reply"
    ;;
  shot)
    out=""
    frames="$DEFAULT_FRAMES"
    while [[ $# -gt 0 ]]; do
      case "$1" in
        -n|--frames|-Frames) frames="$2"; shift 2 ;;
        *)
          if [[ -z "$out" ]]; then
            out="$1"; shift
          else
            die "Unexpected argument: $1"
          fi
          ;;
      esac
    done
    [[ -n "$out" ]] || die "Usage: zpad.sh shot <path.png> [-n frames]"
    out="$(realpath -m "$out")"
    send_cmds "$TIMEOUT_SEC" "frame $frames" >/dev/null
    capture_x11 "$out"
    ;;
  batch)
    [[ $# -ge 1 ]] || die "Usage: zpad.sh batch '<cmd1>' '<cmd2>' ..."
    send_cmds "$TIMEOUT_SEC" "$@"
    ;;
  cmd)
    [[ $# -ge 1 ]] || die "Usage: zpad.sh cmd '<driver command>'"
    send_cmds "$TIMEOUT_SEC" "$*"
    ;;
  *)
    send_cmds "$TIMEOUT_SEC" "$action $*"
    ;;
esac
