#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Wayland menu probe (mitcad#4208, mitcad#4215; a diagnosis tool, not a
# test: it checks nothing and always exits 0): the menus by the keys on
# native Wayland under a headless GNOME Shell (mutter) with real keyboard
# and pointer input (mutter's RemoteDesktop API linked to a ScreenCast
# monitor stream, so PipeWire and WirePlumber run in the probe's own session
# bus) and the client's protocol trace (WAYLAND_DEBUG=1). Floating layout,
# scale 1.5. Everything (runtime folder, settings, logs) stays under
# <output root>/<name>; never on the desktop. Needs gnome-shell, pipewire,
# wireplumber, dbus-run-session and python3-gi.
#
# Usage: menu-probe.sh keys|drag <name> <mitcad binary> <mitcad-cli> <output root>
#   keys: mitcad#4208's key sequence on the demo design (Alt alone, Alt+E,
#         Alt+T, Alt while a menu is open).
#   drag: a sketch (made by <mitcad-cli> from drag-sketch.json) entered by
#         the app's UI script driver (drag-setup.mitcad-ui, which then stays
#         without doing more), then real input: the sketch line dragged with
#         the button held and Alt pressed three times during the drag, a
#         point dragged with Alt held through the release, Printable
#         Circle's diameter placed with Alt pressed three times (button
#         released, then held), and the ☰ menu by Alt alone.
# It prints the menus the session log shows, counts of the popup, key and
# pointer events in the trace, and the first protocol error with the
# requests before it, or the last popup grabs when there is none.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

if [ "${1:-}" != "--inner" ]; then
  mode=${1:?keys or drag} name=${2:?name} app=${3:?binary} cli=${4:?mitcad-cli} root=${5:?output root}
  app=$(realpath "$app") cli=$(realpath "$cli")
  out=$root/$name
  mkdir -p "$out/runtime" "$out/config/glib-2.0/settings" "$out/data" "$out/cache" "$out/work"
  chmod 700 "$out/runtime"
  # center-new-windows: the window's centre is the monitor's, where the
  # drag case's pointer works.
  printf '%s\n' "[org/gnome/mutter]" "experimental-features=['scale-monitor-framebuffer']" \
    "center-new-windows=true" \
    "[org/gnome/desktop/interface]" "enable-hot-corners=false" \
    "[org/gnome/desktop/session]" "idle-delay=uint32 0" \
    "[org/gnome/desktop/screensaver]" "lock-enabled=false" \
    "[org/gnome/shell]" "welcome-dialog-last-shown-version='999'" \
    > "$out/config/glib-2.0/settings/keyfile"
  exec env -u DISPLAY -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS -u XDG_CURRENT_DESKTOP \
    -u XDG_SESSION_TYPE -u XDG_SESSION_ID -u XDG_SESSION_DESKTOP -u DESKTOP_SESSION -u GNOME_DESKTOP_SESSION_ID \
    -u PIPEWIRE_REMOTE -u PIPEWIRE_RUNTIME_DIR \
    XDG_RUNTIME_DIR="$out/runtime" XDG_CONFIG_HOME="$out/config" XDG_DATA_HOME="$out/data" \
    XDG_CACHE_HOME="$out/cache" XDG_STATE_HOME="$out/data/state" GSETTINGS_BACKEND=keyfile \
    dbus-run-session -- bash "$here/menu-probe.sh" --inner "$mode" "$name" "$app" "$cli" "$out" 2> "$out/session-bus.log"
fi

mode=$2 name=$3 app=$4 cli=$5 out=$6
socket=m4215
echo "=== $mode $name ($app) in $out"
# PipeWire and WirePlumber first: mutter's screen-cast stream (which its
# remote-desktop pointer needs for absolute motion) connects to PipeWire.
pipewire > "$out/pipewire.log" 2>&1 &
pw_pid=$!
for _ in $(seq 1 100); do
  [ -S "$out/runtime/pipewire-0" ] && break
  sleep 0.1
done
wireplumber > "$out/wireplumber.log" 2>&1 &
wp_pid=$!
echo "pipewire socket: $([ -S "$out/runtime/pipewire-0" ] && echo present || echo missing)"
sleep 1
__EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json GBM_BACKEND=dri GBM_ALWAYS_SOFTWARE=1 \
  LIBGL_ALWAYS_SOFTWARE=1 gnome-shell --headless --wayland --no-x11 --virtual-monitor 3840x2160 --wayland-display "$socket" \
  > "$out/shell.log" 2>&1 &
shell_pid=$!
stop_all() {
  kill "$shell_pid" 2> /dev/null
  wait "$shell_pid" 2> /dev/null
  kill "$wp_pid" "$pw_pid" 2> /dev/null
  wait "$wp_pid" "$pw_pid" 2> /dev/null
}
for _ in $(seq 1 300); do
  [ -S "$out/runtime/$socket" ] && break
  sleep 0.1
done
if [ ! -S "$out/runtime/$socket" ]; then
  echo "gnome-shell did not start"
  tail -20 "$out/shell.log"
  stop_all
  exit 0
fi
python3 -I "$here/keys.py" prepare "$out/scale" "$out/connector" > "$out/prepare.log" 2>&1
cat "$out/prepare.log"
scale=$(cat "$out/scale" 2> /dev/null || echo 1)
qt_scale=()
case $scale in 1.5*) ;; *) qt_scale=(QT_SCALE_FACTOR=1.5) ;; esac

start=(--demo)
driver=()
if [ "$mode" = drag ]; then
  if ! "$cli" run "$here/drag-sketch.json" --save "$out/work/drag.mitcad" > "$out/cli.log" 2>&1; then
    echo "mitcad-cli could not make the sketch"
    tail -5 "$out/cli.log"
    stop_all
    exit 0
  fi
  start=(--open "$out/work/drag.mitcad")
  driver=(MITCAD_TEST_INPUT="$here/drag-setup.mitcad-ui" MITCAD_TEST_WORK="$out/work" MITCAD_TEST_STEP_MS=100
    MITCAD_TEST_SYNC=1 MITCAD_LOG_TYPED_TEXT=1 MITCAD_SKETCH_FIRST_DIMENSION_SCALE=0 MITCAD_SKETCH_PROJECT_FACE=0
    MITCAD_NEW_DESIGN_VIEW=0 MITCAD_REMEMBER_PANEL_VALUES=0)
fi

env -u DISPLAY WAYLAND_DISPLAY="$socket" QT_QPA_PLATFORM=wayland WAYLAND_DEBUG=1 LIBGL_ALWAYS_SOFTWARE=1 \
  __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \
  "${qt_scale[@]}" "${driver[@]}" MITCAD_RESULT_STORE=off MITCAD_NO_UPDATE_CHECK=1 MITCAD_LANGUAGE=en \
  MITCAD_START_PAGE=0 MITCAD_DESIGN_PRESET=hybrid CUPS_SERVER=/nonexistent/mitcad-probe-cups.sock \
  timeout 300 "$app" --ui=qt --no-mcp --no-recovery --chrome=floating "${start[@]}" > "$out/app.log" 2>&1 &
app_pid=$!
python3 -I "$here/keys.py" "$mode" "$app_pid" "$(cat "$out/connector" 2> /dev/null)" "$out/app.log" \
  "$out/data/*/*/logs/session-*.log" "$out/data/*/session-*.log" "$out/cache/*/*/session-*.log" \
  "$out/data/*/*/*/session-*.log" > "$out/keys.log" 2>&1
cat "$out/keys.log"
if kill -0 "$app_pid" 2> /dev/null; then
  kill "$app_pid"
  wait "$app_pid"
  echo "app ended by the probe (status $?)"
else
  wait "$app_pid"
  echo "app ended by itself, status $?"
fi
stop_all

log=$out/app.log
session=$(find "$out/data" "$out/cache" -name 'session-*.log' 2> /dev/null | head -1)
echo "--- the session log ($session): menus, sketch steps and errors"
[ -n "$session" ] && grep -n "Menus by the keys\|a drag started\|fatal error\|Protocol error\|Window exposed\|Editing sketch\|Command search chose\|Added \|Dragged \|Moved\|Drag snap\|TestDriver\|Sketch finished" \
  "$session" | cut -c1-200 | head -80
echo "--- counted in the protocol trace"
for what in "get_popup(" "xdg_popup[@#][0-9]*.grab(" "xdg_popup[@#][0-9]*.destroy(" \
  "xdg_popup[@#][0-9]*.popup_done(" "xdg_popup[@#][0-9]*.reposition(" "xdg_popup[@#][0-9]*.repositioned(" \
  "wl_keyboard[@#][0-9]*.key(" "wl_pointer[@#][0-9]*.enter(" "wl_pointer[@#][0-9]*.motion(" \
  "wl_pointer[@#][0-9]*.button(" "wl_display[@#]1.error("; do
  printf '%s %s\n' "$(grep -c -- "$what" "$log")" "$what"
done
grep -n "get_popup(\|xdg_popup[@#]\|xdg_positioner[@#][0-9]*\.set_\|xdg_surface[@#][0-9]*\.destroy(\|wl_keyboard[@#][0-9]*\.\(key\|enter\|leave\)(\|wl_pointer[@#][0-9]*\.\(button\|enter\|leave\)(\|\.error(\|fatal\|Protocol" \
  "$log" > "$out/popups.trace"
first=$(grep -n "wl_display[@#]1\.error(\|fatal error\|Protocol error" "$log" | head -1 | cut -d: -f1)
if [ -n "$first" ]; then
  echo "--- the first protocol error (app.log line $first) and the requests before it"
  sed -n "$((first > 3000 ? first - 3000 : 1)),$((first + 2))p" "$log" |
    grep "get_popup(\|xdg_popup[@#]\|xdg_positioner[@#][0-9]*\.set_\|xdg_surface[@#][0-9]*\.destroy(\|wl_keyboard[@#][0-9]*\.key(\|wl_pointer[@#][0-9]*\.button(\|\.error(\|fatal\|Protocol" |
    tail -60 | cut -c1-230
else
  echo "--- no protocol error; the popup grabs and what followed each (grab, popup_done, keys, buttons)"
  grep "xdg_popup[@#][0-9]*\.\(grab\|popup_done\)(\|wl_pointer[@#][0-9]*\.button(\|wl_keyboard[@#][0-9]*\.key(" "$log" |
    tail -60 | cut -c1-200
fi
echo "--- the shell's own lines about the client"
grep -i "error\|popup\|protocol\|WL:\|remote\|screen ?cast\|pipewire" "$out/shell.log" | grep -v "^$" | head -20 | cut -c1-230
echo "--- pipewire / wireplumber errors"
grep -i "error\|fail" "$out/pipewire.log" "$out/wireplumber.log" | head -8 | cut -c1-200
# A diagnosis tool: the last grep finding nothing (no PipeWire errors) is no
# failure of the run (mitcad#4229: both runs ended with 1 under pipefail).
exit 0
