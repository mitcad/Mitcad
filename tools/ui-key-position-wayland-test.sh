#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/KeyPosition.cpp app/framework/KeyPosition.hpp app/framework/ShortcutSequenceWait.cpp
# check-all sources: app/framework/TypedTextLog.cpp app/framework/CommandSearch.cpp app/framework/DisplayPlatform.cpp
# check-all sources: tools/ui-scripts/shortcut-sequences.json
# Shortcuts at their keys' places with a real non-Latin keyboard layout on
# native Wayland (mitcad#5001, GitHub mitcad/Mitcad#1682): the check that
# tools/ui-shortcut-sequences-test.sh makes on X11, through Qt's Wayland
# platform, whose key events carry the XKB keycode (the evdev code + 8) in
# nativeScanCode() and the keysym in nativeVirtualKey().
#
# A headless Weston has no input devices, so this Weston runs with its X11
# backend as a window on the test's own Xvfb display (never the desktop's):
# the display's XKB layout is set to Russian, then Ukrainian (setxkbmap),
# before Weston starts; Weston takes that layout as its keymap (the X
# server's rule names, and the same layout in its own weston.ini) and hands
# each X key on to its Wayland clients with the same keycode. The keys
# xdotool types by the layout's keysyms (Cyrillic_pe at G's place) so reach
# MitCad (MITCAD_WAYLAND=1, no DISPLAY) through wl_keyboard as a person's
# keyboard's do, translated by Qt's Wayland key mapping. Weston's kiosk
# shell gives the app's window the keyboard (UI_WESTON_SHELL chooses
# another shell).
#
# Each layout, with G, R and G, R, R saved for 2-Point Rectangle and 2-Point
# Rounded Rectangle (as tools/ui-scripts/shortcut-sequences.mitcad-ui saves
# them) and the test driver (MITCAD_TEST_INPUT) editing Sketch1 of
# tools/ui-scripts/shortcut-sequences.json, then waiting while this script
# types: G, R and a pause start only 2-Point Rectangle, G, R, R only 2-Point
# Rounded Rectangle, L's place Line once; S's place (ы, і) opens the
# command search, whose field takes L's place as text (no shortcut runs).
# The key log (MITCAD_LOG_KEYS) records what Qt gives for the keys, printed
# as "record (Linux Wayland, <layout>)"; G's place must be XKB keycode 42.
# The Wayland platform has no sync key (app/framework/TestSync.cpp), so
# each step waits for its own log line.
#
# Without Weston, its X11 backend or setxkbmap the test notes so and passes.
# Usage: tools/ui-key-position-wayland-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

title='UI shortcuts by key position with real non-Latin layouts on native Wayland'
skip() {
  echo "note: $1: real layouts on native Wayland not tested"
  echo "PASS: $title (not run here)"
  exit 0
}
command -v weston > /dev/null || skip "weston is not installed (apt-get install weston)"
command -v setxkbmap > /dev/null || skip "setxkbmap is not installed (apt-get install x11-xkb-utils)"
x11_backend=$(ls /usr/lib/*/libweston-*/x11-backend.so /usr/lib64/libweston-*/x11-backend.so \
  /usr/lib/libweston-*/x11-backend.so /usr/local/lib/*/libweston-*/x11-backend.so 2> /dev/null | head -1)
[ -n "$x11_backend" ] || skip "Weston has no X11 backend here"
# The layout is set on the test's own display only.
[ "${MITCAD_UI_VISIBLE:-0}" = 1 ] && skip "MITCAD_UI_VISIBLE=1 (the layout would be set on that display)"

cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
# The test's folder is the compositor's runtime folder too (mktemp: mode
# 0700, as Wayland wants it): its sockets are $work/wl-<layout>.
work=$(mktemp -d "$root/build/ui-key-position-wayland.XXXXXX")
WESTON_PID=""
stop_weston() {
  if [ -n "$WESTON_PID" ]; then
    kill "$WESTON_PID" 2> /dev/null
    wait "$WESTON_PID" 2> /dev/null
  fi
  WESTON_PID=""
}
trap 'ui_cleanup; stop_weston; rm -rf -- "${work:?}"' EXIT

"$cli" run "$here/ui-scripts/shortcut-sequences.json" --save "$work/sequences.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
# G, R and G, R, R for the sketch's rectangles, as Keyboard Shortcuts saves
# them (tools/ui-scripts/shortcut-sequences.mitcad-ui).
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[shortcuts]\nsketch.rectangle="G, R"\nsketch.rectangle_rounded="G, R, R"\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

ui_start_display
echo "ok   the test's own display $DISPLAY"

# OpenGL through Mesa's software renderer (its own EGL vendor when glvnd has
# several), as tools/ui-start-page-wayland-repaint-test.sh.
export LIBGL_ALWAYS_SOFTWARE=1
for vendor in /usr/share/glvnd/egl_vendor.d/50_mesa.json /etc/glvnd/egl_vendor.d/50_mesa.json; do
  if [ -f "$vendor" ]; then
    export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
    break
  fi
done
export MITCAD_LOG_KEYS=1 MITCAD_TEST_STEP_MS=30 MITCAD_TEST_SETTLE_MS=0
# The sync key is X11's and Windows' only; on Wayland it would be a key.
unset MITCAD_TEST_SYNC

# no_new text description: fails when the text is in the log after the mark.
no_new() {
  grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$2: '$1' in the log"
  echo "ok   $2"
}

# wait_step pattern seconds what: until the driver has reached its step
# matching the pattern ("TestDriver: line <n>: <step>").
wait_step() {
  local until=$(($(date +%s) + $2))
  while ! grep -q "^TestDriver: line [0-9]*: $1" "$UI_LOG"; do
    ui_crashed && ui_fail "MitCad crashed before $3"
    grep -q "^TestDriver: FAIL" "$UI_LOG" && ui_fail "the test driver failed before $3"
    kill -0 "$UI_RUNNER" 2> /dev/null || ui_fail "MitCad ended before $3"
    [ "$(date +%s)" -lt "$until" ] || ui_fail "$3 not reached in $2 s"
    sleep 0.2
  done
}

# start_weston layout: Weston on the test's display with that layout's
# keymap; its X window gets the display's keyboard.
start_weston() {
  local socket=wl-$1 window=""
  # A long repeat delay: S's place is held down while the command search
  # opens (below), and a repeat of it must not reach the app.
  printf '[keyboard]\nkeymap_layout=%s\nrepeat-delay=5000\n' "$1" > "$work/weston-$1.ini"
  XDG_RUNTIME_DIR=$work env -u WAYLAND_DISPLAY weston --backend=x11 --renderer=pixman --width=1600 \
    --height=1000 --socket="$socket" --idle-time=0 --config="$work/weston-$1.ini" \
    --shell="${UI_WESTON_SHELL:-kiosk}" --log="$work/weston-$1.log" > /dev/null 2>&1 &
  WESTON_PID=$!
  for _ in $(seq 1 150); do
    [ -S "$work/$socket" ] && break
    kill -0 "$WESTON_PID" 2> /dev/null || break
    sleep 0.1
  done
  [ -S "$work/$socket" ] || { tail -40 "$work/weston-$1.log"; ui_fail "Weston did not start with the $1 layout"; }
  for _ in $(seq 1 50); do
    window=$(xdotool search --onlyvisible --name '^Weston' 2> /dev/null | head -1)
    [ -n "$window" ] && break
    sleep 0.1
  done
  if [ -n "$window" ]; then
    xdotool windowfocus --sync "$window" 2> /dev/null
  else
    echo "note: Weston's window was not found by its name; the keyboard follows the pointer"
  fi
  # Weston's window covers the display at its top left corner, the app's
  # window (fullscreen in the kiosk shell) Weston's output.
  UI_WINDOW=$window X=0 Y=0
  xdotool mousemove 800 500
  echo "ok   Weston $(weston --version 2> /dev/null | awk '{print $2}') with its X11 backend and the $1 keymap"
}

# run_layout layout keysym-at-S: one run of MitCad on Weston with that
# layout, the keys typed at their places.
run_layout() {
  local layout=$1 s_key=$2 driver=$work/$1.mitcad-ui
  echo "--- the $layout layout"
  setxkbmap -display "$DISPLAY" -layout "$layout" || ui_fail "setxkbmap could not set the $layout layout"
  echo "ok   the display's layout is $layout"
  start_weston "$layout"
  {
    echo "expect-ever 'Opened .*sequences\\.mitcad' 60"
    echo "wait-idle 30"
    echo "command view.fit"
    echo "wait-idle"
    echo "mark"
    echo "dblclick-logged '^Timeline Sketch1 at '"
    echo "wait-log '^Editing sketch F1 \\(Sketch1\\)' 30"
    echo "wait-idle"
    echo "focus-widget modelView"
    echo "wait-idle"
    echo "expect-file '$work/go-end-$layout' 600"
    echo "quit"
  } > "$driver"
  XDG_RUNTIME_DIR=$work WAYLAND_DISPLAY=wl-$layout MITCAD_WAYLAND=1 MITCAD_TEST_INPUT=$driver \
    env -u DISPLAY -u QT_QPA_PLATFORM -u QT_XCB_GL_INTEGRATION \
    "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=docked --open "$work/sequences.mitcad" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  wait_step "expect-file" 180 "the sketch was edited ($layout)"
  grep -q "^Display platform: wayland" "$UI_LOG" || ui_fail "MitCad did not run on native Wayland ($layout)"
  echo "ok   MitCad edits Sketch1 on native Wayland"
  xdotool mousemove 800 500
  sleep 0.5

  # The keys reach the app: Shift alone runs nothing.
  ui_mark
  ui_key Shift_L
  ui_expect_new 'Key press: ' "$layout: a key typed on the display reaches MitCad through Weston"

  # G, R and a pause: only 2-Point Rectangle, after the pause.
  ui_mark
  ui_key Cyrillic_pe Cyrillic_ka
  ui_expect_new 'Shortcut sequence waits for a third key: G, R' "$layout: G, R waits for a third key"
  ui_expect_new 'Shortcut sequence after the pause: G, R' "$layout: the pause ends G, R" 10
  ui_expect_new 'Sketch tool 2-Point Rectangle' "$layout: G, R starts 2-Point Rectangle"
  no_new 'Sketch tool 2-Point Rounded Rectangle' "$layout: G, R starts no 2-Point Rounded Rectangle"
  ui_key Escape
  ui_expect_new 'Sketch tool ended: 2-Point Rectangle' "$layout: Esc ends 2-Point Rectangle"

  # G, R, R: only 2-Point Rounded Rectangle, at once.
  ui_mark
  ui_key Cyrillic_pe Cyrillic_ka Cyrillic_ka
  ui_expect_new 'Shortcut sequence: G, R, R' "$layout: G, R, R"
  ui_expect_new 'Sketch tool 2-Point Rounded Rectangle' "$layout: G, R, R starts 2-Point Rounded Rectangle"
  sleep 1.5
  no_new 'Sketch tool 2-Point Rectangle' "$layout: G, R, R starts no 2-Point Rectangle"
  no_new 'Shortcut sequence after the pause: ' "$layout: no pause runs after G, R, R"
  ui_key Escape
  ui_expect_new 'Sketch tool ended: 2-Point Rounded Rectangle' "$layout: Esc ends 2-Point Rounded Rectangle"

  # A one-key shortcut at its place: Line, once.
  ui_mark
  ui_key Cyrillic_de
  ui_expect_new "Shortcut by the key's position: L" "$layout: L's place is matched by its position"
  ui_expect_new 'Sketch tool Line' "$layout: L's place starts Line"
  sleep 0.5
  [ "$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c '^Sketch tool Line$')" = 1 ] ||
    ui_fail "$layout: L's place did not start Line exactly once"
  ui_key Escape
  ui_expect_new 'Sketch tool ended: Line' "$layout: Esc ends Line"

  # The command search at S's place; its field takes L's place as text.
  # The search is a popup (xdg_popup), whose keyboard grab names the input
  # event that opened it: the key press's serial. Weston grants the grab only
  # to the newest key event's serial, so S's place is held down until the
  # search has opened, as a person's finger holds it: xdotool's key (press
  # and release within milliseconds) let the release become the newest
  # event before the app asked, and Weston closed the search at once.
  ui_mark
  xdotool keydown "$s_key"
  ui_expect_new 'Command search opened' "$layout: S's place opens the command search"
  sleep 0.3
  xdotool keyup "$s_key"
  sleep 0.3
  no_new 'Command search closed' "$layout: the command search stays open"
  ui_mark
  ui_key Cyrillic_de
  ui_expect_new 'Key of another script: U+0414 ' "$layout: L's place typed in the search field"
  sleep 0.5
  no_new 'Sketch tool Line' "$layout: the search field's letter starts no Line"
  no_new "Shortcut by the key's position" "$layout: the search field keeps its letter"
  ui_key Escape
  ui_expect_new 'Command search closed' "$layout: Esc closes the command search"

  # The record of what Qt's Wayland platform gives.
  grep -a '^Key of another script: ' "$UI_LOG" | sort -u | sed "s/^/record (Linux Wayland, $layout) /"
  grep -qaE '^Key of another script: U\+041F .*native scan code 42,.* at the place of G$' "$UI_LOG" ||
    ui_fail "$layout: the key log has no native codes of G's place (П, XKB keycode 42)"
  echo "ok   $layout: the key log records G's place as XKB keycode 42"

  : > "$work/go-end-$layout"
  for _ in $(seq 1 300); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "MitCad did not quit after the $layout layout's keys"
  # The app has ended here, so ui_crashed (which counts an ended app as a
  # crash) does not apply: its exit status and the log's crash lines do.
  local status=0
  wait "$UI_RUNNER" 2> /dev/null || status=$?
  UI_RUNNER=""
  grep -q "^TestDriver: FAIL" "$UI_LOG" && ui_fail "the test driver failed ($layout)"
  grep -q "^TestDriver: quit" "$UI_LOG" || ui_fail "the test driver did not reach its end ($layout)"
  grep -qE "SIGSEGV|SIGABRT|terminate called|Aborted|Segmentation fault" "$UI_LOG" &&
    ui_fail "MitCad crashed ($layout)"
  [ "$status" = 0 ] || ui_fail "MitCad ended with status $status after quitting ($layout)"
  echo "ok   $layout: MitCad quit cleanly"
  stop_weston
}

run_layout ru Cyrillic_yeru
run_layout ua Ukrainian_i
ui_finish "$title"
