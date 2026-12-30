#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineTipPlace.hpp app/framework/TestDriverPointer.cpp
# check-all sources: app/framework/DisplayPlatform.cpp app/framework/InterfaceSize.cpp
# check-all sources: tools/ui-scripts/timeline-tooltip-place-wayland.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-tooltip-place-wayland-verify.py
# check-all sources: tools/ui-scripts/timeline-filter-default.json tools/cli
# A Timeline strip cell's and the marker's tooltip clear of the cell on
# native Wayland (mitcad#6192; on X11 ui-timeline-tooltip-place-test.sh,
# mitcad#6004). There the compositor places a tooltip from the request made
# when it is shown, and the widget's own geometry is no proof of its place:
# this test reads the compositor's answer, the configure event of the
# tooltip's popup, from the protocol trace (WAYLAND_DEBUG=1), and compares it
# with the cell's place in its window
# (tools/ui-scripts/timeline-tooltip-place-wayland-verify.py).
#
# MitCad runs with MITCAD_WAYLAND=1 in a headless Weston of the test's own
# (its socket in the test's work folder, no DISPLAY: never on the
# desktop), drawing with Mesa's software renderer. Weston's kiosk shell
# makes the window fill its output, so that the strip is at the bottom with
# room above it. Two starts:
#   1. Floating, scale 1.
#   2. Docked, scale 1.5 (QT_SCALE_FACTOR, as Interface size sets it): the
#      request is in the window's native pixels.
# Each: a feature's cell (a tooltip shown anew), a sketch's cell right after
# it (the shown tooltip used again) and the marker.
#
# Without Weston (apt-get install weston) the test notes so and passes.
# Usage: tools/ui-timeline-tooltip-place-wayland-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

title='UI Timeline tooltip place on native Wayland'
if ! command -v weston > /dev/null; then
  echo "note: weston is not installed (apt-get install weston): native Wayland not tested"
  echo "PASS: $title (not run here)"
  exit 0
fi

cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
# The test's folder is the compositor's runtime folder too (mktemp: mode
# 0700, as Wayland wants it): its socket is $work/wl-0.
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-tooltip-wayland.XXXXXX") || exit 2
WESTON_PID=""
stop_weston() {
  if [ -n "$WESTON_PID" ]; then
    kill "$WESTON_PID" 2> /dev/null
    wait "$WESTON_PID" 2> /dev/null
  fi
  WESTON_PID=""
}
trap 'ui_cleanup; stop_weston; rm -rf -- "${work:?}"' EXIT

"$cli" run "$here/ui-scripts/timeline-filter-default.json" --save "$work/tooltip-place.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }

XDG_RUNTIME_DIR=$work env -u DISPLAY -u WAYLAND_DISPLAY weston --backend=headless --renderer=pixman \
  --width=1600 --height=1000 --socket=wl-0 --idle-time=0 --no-config --shell="${UI_WESTON_SHELL:-kiosk}" \
  --log="$work/weston.log" > /dev/null 2>&1 &
WESTON_PID=$!
for _ in $(seq 1 100); do
  [ -S "$work/wl-0" ] && break
  kill -0 "$WESTON_PID" 2> /dev/null || break
  sleep 0.1
done
[ -S "$work/wl-0" ] || { cat "$work/weston.log"; ui_fail "Weston did not start"; }
echo "ok   Weston $(weston --version 2> /dev/null | awk '{print $2}'), headless, socket $work/wl-0"

# OpenGL through Mesa's software renderer (its own EGL vendor when glvnd has
# several), as ui-start-page-wayland-repaint-test.sh.
export MITCAD_TEST_STEP_MS=30 MITCAD_TEST_SETTLE_MS=0
export LIBGL_ALWAYS_SOFTWARE=1
for vendor in /usr/share/glvnd/egl_vendor.d/50_mesa.json /etc/glvnd/egl_vendor.d/50_mesa.json; do
  if [ -f "$vendor" ]; then
    export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
    break
  fi
done

# show_trace: the tooltips' requests and answers, for a failure's cause.
show_trace() {
  grep -E 'TestDriver: (FAIL|line [0-9]+: timeline)|^Timeline tooltip asked|xdg_popup|xdg_positioner' "$UI_LOG" |
    tail -80
}

# run_case chrome scale: one start of MitCad on the compositor with the
# input script, then the compositor's place of each tooltip.
run_case() {
  local chrome=$1 scale=$2 what="$1, scale $2" until
  echo "--- $what"
  # The log of this run only.
  : > "$UI_LOG"
  XDG_RUNTIME_DIR=$work WAYLAND_DISPLAY=wl-0 MITCAD_WAYLAND=1 QT_SCALE_FACTOR=$scale WAYLAND_DEBUG=1 \
    QT_WAYLAND_DISABLE_WINDOWDECORATION=1 \
    MITCAD_TEST_INPUT=$here/ui-scripts/timeline-tooltip-place-wayland.mitcad-ui \
    env -u DISPLAY -u QT_QPA_PLATFORM -u QT_XCB_GL_INTEGRATION \
    "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome="$chrome" --open "$work/tooltip-place.mitcad" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  until=$(($(date +%s) + 90))
  while kill -0 "$UI_RUNNER" 2> /dev/null; do
    [ "$(date +%s)" -lt "$until" ] || { show_trace; ui_fail "the run did not end in 90 s ($what)"; }
    sleep 0.2
  done
  wait "$UI_RUNNER" || { show_trace; ui_fail "the test driver failed ($what)"; }
  UI_RUNNER=""
  grep -q '^TestDriver: done' "$UI_LOG" || ui_fail "the script did not run to its end ($what)"
  grep -q '^Display platform: wayland' "$UI_LOG" || ui_fail "MitCad did not run on native Wayland ($what)"
  python3 -I "$here/ui-scripts/timeline-tooltip-place-wayland-verify.py" "$UI_LOG" "$scale" \
    Extrude1 Sketch1 marker || { show_trace; ui_fail "a tooltip is not clear of its cell ($what)"; }
}

run_case floating 1
run_case docked 1.5
ui_finish "$title"
