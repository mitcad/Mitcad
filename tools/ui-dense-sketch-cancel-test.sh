#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSketchEntry.cpp app/sketch/PreparedSketch.hpp app/MainWindowJobs.cpp
# check-all sources: app/framework/ComputeProgress.cpp app/framework/BusyTurns.cpp app/MainWindowSketchCancel.cpp
# Entering sketch mode on a dense drawing shows its progress and can be
# canceled (mitcad#6364). A design with the generated dense drawing of
# tools/ui-dense-dxf-test.sh (22571 curves, 27621 points) as Sketch1 and a
# rectangle as Sketch2 after it, so that editing Sketch1 also moves the
# timeline marker back. Sketch1 is picked, then double-clicked on the
# timeline:
#   1. The reading made 2.5 s longer (MITCAD_TEST_JOB_SLEEP_MS): the
#      progress dialog shows; Esc in it while the sketch is read: sketch
#      mode is never entered, the selection, the view, the timeline marker
#      and the design (its title without the mark of a change) stay.
#   2. The same with Esc pressed once the window changes to sketch mode,
#      which holds its thread: sketch mode is left again right after, the
#      view, the selection and the marker are back, the design unchanged.
#   3. A new start without the delay: Sketch2, an ordinary sketch, opens
#      without the dialog; Sketch1 opens with it, shown before the window
#      changes and gone once sketch mode is drawn, and the sketch then
#      takes the input. Both are left with Finish Sketch (Ctrl+Return): Esc
#      leaves a sketch only with a preference that is off by default.
#
# Runs headless on Xvfb (see ui-test-lib.sh). The design is written to
# UI_DENSE_CANCEL_WORK, which is left, or else to a temporary folder.
# Usage: tools/ui-dense-sketch-cancel-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "$0")" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=${UI_DENSE_CANCEL_WORK:-}
if [ -n "$WORK" ]; then
  mkdir -p "$WORK"
  WORK=$(cd "$WORK" && pwd)
  ui_clear_design_locks "$WORK"
  trap 'ui_cleanup' EXIT
else
  root=$(cd "$here/.." && pwd)
  mkdir -p "$root/build"
  WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-dense-sketch-cancel.XXXXXX") || exit 2
  trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
fi

export MITCAD_LOG_TIMING=1
# ui_key_ready: Ctrl+Return after a progress dialog that closed itself.
export MITCAD_LOG_SHORTCUTS=1
# As a user runs it: these log every curve's place.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES

python3 -I "$here/cli/dense-dxf-timing-test.py" --write-dxf "$WORK/drawing.dxf" ||
  { echo "FAIL: the drawing was not written"; exit 1; }
cat > "$WORK/design.json" << EOF
[{"cmd": "sketch.create", "plane": "xy"},
 {"cmd": "sketch.import_dxf", "sketch": "F1", "path": "$WORK/drawing.dxf"},
 {"cmd": "sketch.create", "plane": "xy"},
 {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 20, "height": 10}]
EOF
"$CLI" run "$WORK/design.json" --save "$WORK/drawing.mitcad" > "$WORK/cli.log" 2>&1 ||
  { tail -20 "$WORK/cli.log"; echo "FAIL: the design was not made"; exit 1; }

# no_new "text" description: no line with the text since the mark.
no_new() {
  if grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    ui_fail "$2: '$1' in the log"
  fi
  echo "ok   $2"
}
# line_of "start of a line": the number of the first such line since the
# mark, 0 for none.
line_of() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    WANT="$1" awk 'index($0, ENVIRON["WANT"]) == 1 && !at { at = NR } END { print at + 0 }'
}
# unchanged description: the window's title has no mark of a change: the
# design as it was opened, the timeline marker with it.
unchanged() {
  local title=""
  for _ in $(seq 1 25); do
    title=$(ui_window_title)
    [ "$title" = "drawing.mitcad - MitCad" ] && { echo "ok   $1"; return; }
    sleep 0.2
  done
  ui_fail "$1: the title is '$title'"
}
# open_design: a start with the design, shown.
open_design() {
  ui_start_app --open "$WORK/drawing.mitcad"
  ui_expect_log "Opened $WORK/drawing.mitcad" "the design opened"
  ui_wait_idle
  ui_sync
  unchanged "the design as it was saved"
}
# double_click_dense: Sketch1 double-clicked on the timeline (once more when
# xdotool's clicks were taken as two), its progress shown and the dialog
# given the keyboard.
double_click_dense() {
  local attempt
  for attempt in 1 2; do
    sleep 0.6 # not a double-click with the click before
    ui_mark
    ui_double_click_logged "Timeline Sketch1"
    for _ in $(seq 1 60); do
      if [ "$(line_of "Progress dialog shown: open sketch")" -gt 0 ]; then
        echo "ok   the progress shows while the sketch is read"
        ui_focus_dialog '^Computing$'
        return
      fi
      ui_crashed && ui_fail "crashed at the double-click on the dense sketch"
      sleep 0.05
    done
    echo "note: no progress after the double-click (attempt $attempt)"
  done
  ui_fail "no progress dialog while the dense sketch opened"
}

ui_start_display

echo "--- Esc while the sketch is read"
export MITCAD_TEST_JOB_SLEEP_MS="open sketch=2500"
open_design
ui_mark
ui_click_logged "Timeline Sketch1"
ui_expect_new "Selected: 1 sketch [sketch F1" "the dense sketch picked"
double_click_dense
ui_key Escape
ui_expect_new "Sketch entry cancelled: F1 (Sketch1), before sketch mode" "canceled before sketch mode" 10
ui_focus_main
no_new "Sketch mode enter started" "sketch mode was not entered"
no_new "Editing sketch" "no sketch is edited"
no_new "Selected: " "the selection stayed"
no_new "Sketch view glide started" "the view stayed"
no_new "Sketch steps: " "the timeline stayed in its place"
unchanged "the design and the timeline marker stayed"

echo "--- Esc while the window changes to sketch mode"
double_click_dense
entered=0
for _ in $(seq 1 1500); do
  entered=$(line_of "Sketch mode enter started at ")
  [ "$entered" -gt 0 ] && break
  sleep 0.02
done
[ "$entered" -gt 0 ] || ui_fail "sketch mode was not entered within 30 s"
xdotool key Escape
ui_expect_new "Sketch entry cancelled: F1 (Sketch1), sketch mode left again" "canceled during the change" 10
ui_focus_main
ui_expect_new "Progress dialog of the batch closed after" "the dialog went"
ui_expect_new "View: camera restored" "the view is as it was"
ui_expect_new "Selected: 1 sketch [sketch F1" "the sketch is selected again"
unchanged "the design and the timeline marker are as they were"
ui_crashed && ui_fail "crashed after the cancels"
ui_stop_app

echo "--- Without a cancel"
unset MITCAD_TEST_JOB_SLEEP_MS
open_design
ui_double_click_expect "Timeline Sketch2" "Editing sketch F2 (Sketch2)" "an ordinary sketch opens"
no_new "Progress dialog shown" "no progress flashes for it"
ui_key_ready
ui_mark
ui_key ctrl+Return
ui_expect_new "Sketch finished" "left again"
ui_sync
ui_double_click_expect "Timeline Sketch1" "Editing sketch F1 (Sketch1)" "the dense sketch opens"
ui_expect_new "Progress dialog of the batch closed after" "its progress went once it was shown"
SHOWN=$(line_of "Progress dialog shown: ")
ENTERED=$(line_of "Sketch mode enter started at ")
ENDED=$(line_of "Sketch mode enter ended at ")
CLOSED=$(line_of "Progress dialog of the batch closed after")
[ "$SHOWN" -gt 0 ] && [ "$SHOWN" -lt "$ENTERED" ] && [ "$ENDED" -lt "$CLOSED" ] ||
  ui_fail "the progress did not show through the entry: shown at line $SHOWN, the entry $ENTERED to $ENDED, closed at $CLOSED"
echo "ok   the progress showed from before the entry until after it"
no_new "Sketch entry cancelled" "nothing canceled it"
ui_key_ready
ui_mark
ui_key ctrl+Return
ui_expect_new "Sketch finished" "the sketch took the input" 10
unchanged "the design is as it was"
ui_finish "a dense sketch opens with progress, and Cancel leaves the design as it was"
