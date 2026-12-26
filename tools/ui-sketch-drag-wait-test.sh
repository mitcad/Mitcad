#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJobs.cpp app/MainWindow.cpp app/framework/DocumentSession.cpp
# check-all sources: app/sketch/SketchController.cpp
# A sketch drag's step waits for its job without drawing frames, and the
# window's modified mark follows as the drag ends (mitcad#4603, after
# mitcad#4367; GitHub mitcad/Mitcad#1440). On xcb the first step of a drag
# took 141 ms: its job outlasted the first wait, the wait's event loop drew
# two frames (one swap 93 ms with a software renderer), and the step ended
# only when the loop returned; the step also set the modified mark, 11 ms.
# With MITCAD_LOG_TIMING and each sketch.drag job made 120 ms longer
# (MITCAD_TEST_JOB_SLEEP_MS), in a saved design of a sketch with a
# rectangle, opened unmodified:
#   - the view fitted (F6), the rectangle's bottom line dragged: the steps whose job outlasted the
#     first wait log "Computing sketch.drag: waited for without drawing";
#     no frame is drawn between such a job's start and its end, and no
#     progress dialog shows;
#   - the worker's own time is logged next to the wait ("Computing
#     sketch.drag: the worker began it after … ms and took … ms" and
#     "Timing worker: …, sketch.drag");
#   - no step sets the modified mark ("held drag: modified mark at the
#     drop" instead); the drop's refresh sets it ("Timing title: …,
#     modified mark" after "Dragged c…").
# The drag's timings themselves: tools/sketch-drag-timing.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-drag-wait-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_LOG_TIMING=1
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Overwritten by the next run.
work=$root/build/ui-sketch-drag-wait
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT

# since_mark pattern: the lines logged since ui_mark that match the
# extended regular expression.
since_mark() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E -- "$1"
}
count_since_mark() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE -- "$1"
}

cat > "$work/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 20}
]
EOF
"$cli" run "$work/model.json" --save "$work/drag.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli did not make the design"; exit 1; }

ui_start_display
MITCAD_TEST_JOB_SLEEP_MS="sketch.drag=120" ui_start_app --open "$work/drag.mitcad" --no-native-dialogs

echo "--- The sketch opened, the design unmodified"
ui_expect_log "Opened" "the design opened"
ui_step "edit Sketch1 (double-click)"    ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F1" "the sketch edited"
ui_sync
# The opened design's view need not show the whole rectangle (its top line
# was under the toolbar): fitted, the view logs its new "Sketch view".
ui_mark
ui_step "fit (F6)"                       ui_key F6
ui_sync
ui_expect_new "Sketch view " "the fitted sketch view logged"

echo "--- A drag of the rectangle's bottom line"
ui_mark
ui_step "drag the bottom line down"      ui_sketch_drag 20 0 20 -3
ui_expect_new "Dragged c" "the line dragged"
ui_sync

WAITED=$(count_since_mark '^Computing sketch\.drag: waited for without drawing \(a sketch drag.s step\), [0-9]+ ms$')
[ "$WAITED" -ge 1 ] || ui_fail "no drag step's job was waited for without drawing"
echo "ok   $WAITED drag step(s) waited for their job without drawing"
DIALOGS=$(count_since_mark '^Progress dialog shown: sketch\.drag')
[ "$DIALOGS" -eq 0 ] || ui_fail "a drag step showed the progress dialog $DIALOGS time(s)"
# No frame between a waited job's start and its end.
DRAWN=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | awk '
  /^Computing sketch\.drag started$/ { open = 1; next }
  /^Computing sketch\.drag: waited for without drawing/ { open = 0; next }
  /^Computing sketch\.drag done in/ { open = 0; next }
  open && /^Timing frame: / { n++ }
  END { print n + 0 }')
[ "$DRAWN" -eq 0 ] || ui_fail "$DRAWN frame(s) drawn while a drag step waited for its job"
echo "ok   no frame drawn while a drag step waited for its job, no progress dialog"

WORKER=$(count_since_mark '^Computing sketch\.drag: the worker began it after [0-9.]+ ms and took [0-9.]+ ms$')
[ "$WORKER" -ge 1 ] || ui_fail "the worker's own time of a slow drag step was not logged"
TIMED=$(count_since_mark '^Timing worker: [0-9.]+ ms, sketch\.drag \(began after [0-9.]+ ms(, waited for a processor [0-9.]+ ms)?\)$')
[ "$TIMED" -ge 1 ] || ui_fail "no \"Timing worker\" line of sketch.drag"
echo "ok   the worker's own time logged ($WORKER slow step(s), $TIMED timing line(s))"

# The steps up to the drop: none sets the mark; the drop's refresh does.
DROP=$(grep -n '^Dragged c' "$UI_LOG" | tail -1 | cut -d: -f1)
STEPS=$(sed -n "$((UI_MARK + 1)),$((DROP - 1))p" "$UI_LOG")
SET=$(printf '%s\n' "$STEPS" | grep -cE '^Timing title: [0-9.]+ ms, (.*, )?modified mark')
[ "$SET" -eq 0 ] || ui_fail "a drag step set the modified mark ($SET time(s))"
HELD=$(printf '%s\n' "$STEPS" | grep -cE '^Timing title: [0-9.]+ ms, (.*, )?held drag: modified mark at the drop')
[ "$HELD" -ge 1 ] || ui_fail "no drag step logged the modified mark waiting for the drop"
AFTER=$(tail -n +"$DROP" "$UI_LOG" | grep -cE '^Timing title: [0-9.]+ ms, (.*, )?modified mark')
[ "$AFTER" -ge 1 ] || ui_fail "the modified mark was not set as the drag ended"
echo "ok   the modified mark set as the drag ended, not in its steps"

ui_finish 'UI sketch drag steps without frames in their wait, the modified mark at the drop'
