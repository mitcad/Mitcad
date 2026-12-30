#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PaintWatch.cpp app/framework/PaintWatch.hpp app/files/StartPage.cpp
# check-all sources: app/MainWindowStart.cpp app/MainWindow.cpp app/OcctViewer.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/framework/DisplayPlatform.cpp app/main.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverEnvironment.cpp tools/cli
# The Start page and the panels over the 3D view stay drawn on a repaint of
# the whole window on native Wayland (mitcad#4388, the run that
# mitcad#4349's fix lacked; GitHub mitcad/Mitcad#1454). There the title
# bar's buttons, which Qt draws itself, ask the window for a frame on hover
# and Qt repaints the whole window for it; the Start page, which declared
# itself opaque and covers the whole window in the Floating layout, went
# blank over the view.
#
# MitCad runs on Qt's Wayland platform (MITCAD_WAYLAND=1) in a headless
# Weston compositor of the test's own (its socket in the test's folder under
# build/, no DISPLAY: never on the desktop), drawing with Mesa's software
# renderer, as tools/ui-sketch-idle-memory-wayland-test.sh does. A headless
# Weston has no pointer to hover the title bar with, so the in-process test
# driver (MITCAD_TEST_INPUT, app/framework/TestDriver.hpp) asks the window
# for the same frame (its window-repaint step: QWindow::requestUpdate,
# which Qt answers with a repaint of the whole window). The window's paint
# watch (app/framework/PaintWatch.hpp) logs that repaint as "Paint check
# after a repaint of the whole window: painted and presented: …"; each run
# expects that line after the request, on the Wayland platform at the run's
# scale, with nothing "not painted" or "painted, not presented" and no
# "opaque widgets cover the whole window":
#   - no design open (MITCAD_START_PAGE=1): the Start page painted and
#     presented;
#   - a design open (mitcad-cli: a sketch and its extrusion): the toolbar
#     panel painted and presented, in a frame with the 3D view (a "View
#     composition: platform wayland" line; the round's frame is the view's
#     own frameSwapped).
# Each in the Floating and the Docked layout, at scale 1 and 1.5
# (QT_SCALE_FACTOR). And once the check of the check: the Start page
# declared opaque again (the driver's start-page-opaque on, the mistake
# mitcad#4349 fixed), Floating at scale 1, the round must name it among the
# opaque widgets that cover the whole window, which fails the runs above.
#
# Usage: tools/ui-start-page-wayland-repaint-test.sh [--chrome=floating|docked] [--scale=1|1.5]
#          [--design|--no-design]
#   Without arguments every run (both layouts, both scales, with and without
#   a design, and the check of the check); an argument keeps only its runs
#   (and leaves the check of the check out).
# Without Weston (apt-get install weston) the test notes so and passes.

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)

CHROMES="floating docked"
SCALES="1 1.5"
DESIGNS="no yes"
SELF_CHECK=1
for argument in "$@"; do
  case $argument in
  --chrome=floating | --chrome=docked) CHROMES=${argument#--chrome=} SELF_CHECK=0 ;;
  --scale=1 | --scale=1.5) SCALES=${argument#--scale=} SELF_CHECK=0 ;;
  --design) DESIGNS=yes SELF_CHECK=0 ;;
  --no-design) DESIGNS=no SELF_CHECK=0 ;;
  *)
    echo "usage: $0 [--chrome=floating|docked] [--scale=1|1.5] [--design|--no-design]" >&2
    exit 2
    ;;
  esac
done

. "$here/ui-test-lib.sh"

if ! command -v weston > /dev/null; then
  echo "note: weston is not installed (apt-get install weston): native Wayland not tested"
  echo "PASS: UI Start page on a repaint of the whole window on native Wayland (not run here)"
  exit 0
fi

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
# The test's folder is the compositor's runtime folder too (mktemp: mode
# 0700, as Wayland wants it): its socket is $WORK/wl-0.
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-start-page-wayland.XXXXXX") || exit 2
FILE=$WORK/repaint.mitcad
WESTON_PID=""
stop_weston() {
  if [ -n "$WESTON_PID" ]; then
    kill "$WESTON_PID" 2> /dev/null
    wait "$WESTON_PID" 2> /dev/null
  fi
  WESTON_PID=""
}
trap 'ui_cleanup; stop_weston; rm -rf -- "${WORK:?}"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 25},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# Weston, headless, with its software renderer; no screen blanking (an idle
# output would stop the frames a client waits for). One compositor for all
# the runs.
XDG_RUNTIME_DIR=$WORK env -u DISPLAY -u WAYLAND_DISPLAY weston --backend=headless --renderer=pixman \
  --width=1600 --height=1000 --socket=wl-0 --idle-time=0 --no-config --shell="${UI_WESTON_SHELL:-desktop}" \
  --log="$WORK/weston.log" > /dev/null 2>&1 &
WESTON_PID=$!
for _ in $(seq 1 100); do
  [ -S "$WORK/wl-0" ] && break
  kill -0 "$WESTON_PID" 2> /dev/null || break
  sleep 0.1
done
[ -S "$WORK/wl-0" ] || { cat "$WORK/weston.log"; ui_fail "Weston did not start"; }
echo "ok   Weston $(weston --version 2> /dev/null | awk '{print $2}'), headless, socket $WORK/wl-0"

# OpenGL through Mesa's software renderer (its own EGL vendor when glvnd has
# several).
export MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_SETTLE_MS=0
export LIBGL_ALWAYS_SOFTWARE=1
for vendor in /usr/share/glvnd/egl_vendor.d/50_mesa.json /etc/glvnd/egl_vendor.d/50_mesa.json; do
  if [ -f "$vendor" ]; then
    export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
    break
  fi
done

REQUESTED='TestDriver: a repaint of the whole window requested'
ROUND='Paint check after a repaint of the whole window: '
COVER='opaque widgets cover the whole window'

# round_line: the first round's line after the driver's request (empty
# when there is none).
round_line() {
  local from
  from=$(grep -n -m 1 "^$REQUESTED" "$UI_LOG" | cut -d: -f1)
  [ -n "$from" ] || return 0
  tail -n +"$from" "$UI_LOG" | grep -m 1 "^$ROUND"
}

# round_problem line scale names…: what is wrong with the round's line for
# a window at that scale whose named widgets must be painted and presented;
# nothing when it is right.
round_problem() {
  local line=$1 scale=$2 presented name
  shift 2
  if [ -z "$line" ]; then
    echo "no round after the request"
    return
  fi
  [[ $line == *"(the window exposed, platform wayland, scale $scale)" ]] ||
    echo "not the exposed window on the Wayland platform at scale $scale;"
  [[ $line != *"not painted: "* ]] || echo "widgets shown and not painted;"
  [[ $line != *"painted, not presented: "* ]] || echo "widgets painted, not presented;"
  [[ $line != *"$COVER"* ]] || echo "opaque widgets cover the whole window;"
  presented=""
  if [[ $line == *"painted and presented: "* ]]; then
    presented=${line#*painted and presented: }
    presented=${presented%%;*}
    presented=${presented%% (the window*}
  fi
  for name in "$@"; do
    [[ ", $presented, " == *", $name, "* ]] || echo "$name not painted and presented;"
  done
}

# run_case chrome scale design opaque: one start of MitCad on the
# compositor, the driver's request for a repaint of the whole window and
# the round's line checked (opaque=yes: the check of the check).
run_case() {
  local chrome=$1 scale=$2 design=$3 opaque=$4 title line problem from
  title="$chrome, scale $scale, $([ "$design" = yes ] && echo "a design open" || echo "no design open")"
  [ "$opaque" = yes ] && title="$title, the Start page declared opaque"
  echo "--- $title"
  # The log of this run only.
  : > "$UI_LOG"
  {
    if [ "$design" = yes ]; then
      echo "expect-ever 'Opened .*repaint\\.mitcad' 60"
      echo "wait-idle 60"
    else
      echo "expect-ever '^Start page shown' 60"
    fi
    echo "expect-ever '^Paint check after the window was shown: ' 60"
    [ "$opaque" = yes ] && echo "start-page-opaque on"
    echo "wait-idle 60"
    echo "mark"
    echo "window-repaint"
    echo "wait-log '^Paint check after a repaint of the whole window: ' 30"
    echo "quit"
  } > "$WORK/repaint.mitcad-ui"
  local -a open=()
  [ "$design" = yes ] && open=(--open "$FILE")
  XDG_RUNTIME_DIR=$WORK WAYLAND_DISPLAY=wl-0 MITCAD_WAYLAND=1 QT_SCALE_FACTOR=$scale \
    MITCAD_START_PAGE=$([ "$design" = yes ] && echo 0 || echo 1) MITCAD_TEST_INPUT=$WORK/repaint.mitcad-ui \
    env -u DISPLAY -u QT_QPA_PLATFORM -u QT_XCB_GL_INTEGRATION \
    "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome="$chrome" "${open[@]}" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  local until=$(($(date +%s) + 180))
  while kill -0 "$UI_RUNNER" 2> /dev/null; do
    grep -q "^TestDriver: FAIL" "$UI_LOG" && ui_fail "the test driver failed ($title)"
    [ "$(date +%s)" -lt "$until" ] || ui_fail "the run did not end in 180 s ($title)"
    sleep 0.5
  done
  wait "$UI_RUNNER" 2> /dev/null
  UI_RUNNER=""
  grep -q "^TestDriver: FAIL" "$UI_LOG" && ui_fail "the test driver failed ($title)"
  grep -q "^TestDriver: quit" "$UI_LOG" || ui_fail "the test driver did not reach its end ($title)"
  grep -q "^Display platform: wayland" "$UI_LOG" || ui_fail "MitCad did not run on native Wayland ($title)"
  line=$(round_line)
  if [ "$opaque" = yes ]; then
    # The check of the check: the round names the declared page, and the
    # check of the runs above fails on it.
    [[ $line == *"$COVER: Start page"* ]] ||
      ui_fail "the Start page declared opaque over the whole window, and the round did not name it ($title): ${line:-no round after the request}"
    problem=$(round_problem "$line" "$scale" "Start page")
    [ -n "$problem" ] || ui_fail "the check passed a Start page declared opaque ($title): $line"
    echo "ok   the round names the opaque Start page and the check fails on it: $problem"
    return
  fi
  if [ "$design" = yes ]; then
    grep -q "^View composition: platform wayland" "$UI_LOG" || ui_fail "no View composition: line on Wayland ($title)"
    problem=$(round_problem "$line" "$scale" "toolbar panel")
  else
    from=$(grep -n -m 1 "^$REQUESTED" "$UI_LOG" | cut -d: -f1)
    local UI_MARK=$((${from:-1} - 1))
    ui_expect_none -E "^Start page hidden" "still on the Start page when the window repainted ($title)"
    problem=$(round_problem "$line" "$scale" "Start page")
  fi
  [ -z "$problem" ] || ui_fail "$title: $problem ${line:-}"
  echo "ok   ${line#Paint check }"
}

for chrome in $CHROMES; do
  ui_layout_pass "$chrome" || continue
  for scale in $SCALES; do
    for design in $DESIGNS; do
      run_case "$chrome" "$scale" "$design" no
    done
  done
done
if [ "$SELF_CHECK" = 1 ]; then
  run_case floating 1 no yes
fi
ui_finish "UI Start page on a repaint of the whole window on native Wayland"
