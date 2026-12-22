#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/files app/OcctViewer.cpp app/view/SketchEntityBatch.cpp app/MainWindowVisibility.cpp app/view/ViewEdges.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/commands/ExtrudeCommands.cpp app/framework/DisplayMeshes.cpp geometry/src/smooth_seams.cpp app/browser/DocumentSnapshot.cpp app/commands/CommandSupport.cpp core/model/src/document/profile_hashes.rs app/MainWindowBrowserCurves.cpp core/model-api/src/sketch_curves.rs core/model-base/src/topo.rs
# The reporter's files of GitHub mitcad/Mitcad#1285 in the window, each
# stage timed (mitcad#5257, a follow-up of mitcad#4966 and mitcad#4885),
# when the private test files have them (MITCAD_MITCAD_REPORTED,
# github-1285/: the archives 9be7d92b and 433afb75 found by their content
# ids, the first 8 hex digits of their SHA-256, and in them the dense
# drawing b04f337f and the design f54dc519; never committed; the test is
# skipped without the folder and fails when the folder has neither):
#   - the drawing inserted into a new sketch of an empty design with
#     File > Import (the Insert DXF dialog's defaults; --open opens a DXF
#     file as a drawing since mitcad#4736, mitcad#5618): the window shown,
#     the insert (from its logged start, the dialog answered, to its logged
#     end), and sketch mode (the sketch edited from the timeline, until the
#     window answers);
#   - the design opened: Extrude2 and Extrude3 each edited from the
#     timeline (until its panel and preview are shown and the window
#     answers; then Esc), and a sketch added on XZ.
# Every time is printed ("Reported times: ..."), with each run's Timing
# lines of 100 ms or more (frames from 1 s), so that the ticket records
# them; there are no limits here (tools/ui-dense-dxf-test.sh has them for
# the generated drawing): the test fails only when a stage does not
# happen. Each Extrude edit is set against its model jobs' time plus 1 s
# (mitcad#5397, "Reported goal: ..."), and the drawing's sketch mode against
# 3 s less the time the UI thread waited for a processor (mitcad#5495), a
# failure only with UI_DENSE_DXF_REPORTED_GOALS_FAIL=1. The design's bodies
# set aside, shown again or drawn anew, and each slow body's drawing steps
# ("Timing body drawn"), are printed too (mitcad#5492), with the edge
# copies' own steps, the profiles query's parts in the model and what a
# slow frame swap waited for (mitcad#5649), and each edit's own steps in
# their order, from 20 ms, with its model jobs (mitcad#5714).
#
# Runs headless on Xvfb (see ui-test-lib.sh). The files are unpacked into
# UI_DENSE_DXF_REPORTED_WORK (build/ui-dense-dxf-reported by default).
# Usage: tools/ui-dense-dxf-reported-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "$0")" && pwd)

export MITCAD_LOG_TIMING=1
# As a user runs it: without the UI tests' logs of pick places and volumes.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES
# The window of the design may come only once it is computed.
export UI_WINDOW_WAIT=${UI_WINDOW_WAIT:-600}
WORK=${UI_DENSE_DXF_REPORTED_WORK:-$here/../build/ui-dense-dxf-reported}
mkdir -p "$WORK/unpacked"
trap 'ui_cleanup' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-1285"
for candidate in "$reported"/*.zip; do
  [ -f "$candidate" ] || continue
  case $(content_id "$candidate") in
  9be7d92b | 433afb75)
    (cd "$WORK/unpacked" && cmake -E tar xf "$candidate") || ui_fail "a reported archive was not unpacked"
    ;;
  esac
done
DRAWING=""
DESIGN=""
while IFS= read -r candidate; do
  case $(content_id "$candidate") in
  b04f337f) DRAWING=$candidate ;;
  f54dc519) DESIGN=$candidate ;;
  esac
done < <(find "$WORK/unpacked" -type f \( -name '*.dxf' -o -name '*.mitcad' \) -not -path '*__MACOSX*' 2> /dev/null |
  sort)
if [ -z "$DRAWING" ] || [ -z "$DESIGN" ]; then
  # The test files have the report's folder: files not found there are a
  # failure, not a skip, so that the test cannot pass unseen when the
  # archives are renamed or replaced.
  if [ -n "$(find "$reported" -maxdepth 1 -type f -name '*.zip' 2> /dev/null)" ]; then
    ui_fail "the test files' folder of the report holds not both the drawing b04f337f and the design f54dc519"
  fi
  echo "skip the reported files of the private test files (MITCAD_MITCAD_REPORTED/github-1285)"
  echo "PASS: the reporter's drawing and design timed in the window (skipped)"
  exit 0
fi
# Under names of their own (the log names the drawing by its file).
cp "$DRAWING" "$WORK/reported-drawing.dxf"
cp "$DESIGN" "$WORK/reported-design.mitcad"

now_ms() { echo $(($(date +%s%N) / 1000000)); }
# wait_line "start of a line" count seconds: waits until the log has more
# than count lines starting so; status 1 after the seconds or a crash.
wait_line() {
  local i
  for i in $(seq 1 $(($3 * 10))); do
    [ "$(grep -c "^$1" "$UI_LOG")" -gt "$2" ] && return 0
    ui_crashed && return 1
    sleep 0.1
  done
  return 1
}
# wait_text "text" count seconds: as wait_line, for lines holding the text
# anywhere.
wait_text() {
  local i
  for i in $(seq 1 $(($3 * 10))); do
    [ "$(grep -cF -- "$1" "$UI_LOG")" -gt "$2" ] && return 0
    ui_crashed && return 1
    sleep 0.1
  done
  return 1
}
# timing_lines what: the run's Timing lines of 100 ms or more (frames from
# 1 s), as tools/ui-dense-dxf-test.sh prints them.
timing_lines() {
  echo "Timing lines of 100 ms or more of $1 (frames of 1 s or more):"
  grep -E '^Timing .*: [0-9]+(\.[0-9]+)? ms' "$UI_LOG" |
    awk '{ least = ($0 ~ /^Timing (frame|frame swap|pointer to frame|view paint layer[a-z ]*):/) ? 1000 : 100
           for (i = 1; i <= NF; i++) if ($(i) == "ms" || $(i) == "ms,") { v = $(i - 1); gsub(/[^0-9.]/, "", v); if (v + 0 >= least) { print "  " $0; break } } }' |
    head -150
  grep -E '^View sketch batches: ' "$UI_LOG" | tail -1 | sed 's/^/  /'
}
# body_lines what: how the run's bodies were set aside, shown again or
# drawn anew, and the edge copies a body drawn anew took from those set
# aside (mitcad#5492), so that the ticket sees which draw of an edit was
# saved and why one was not. With the edge copies the model's jobs made
# (mitcad#5609: "Display edge copies of set_marker: ..."), and those a body
# took from the bodies made before by their curves.
body_lines() {
  echo "Bodies set aside, shown again or drawn anew in $1:"
  grep -E '^View (bodies set aside|bodies shown again as set aside|body .* (not set aside|drawn anew|edge copies))' \
    "$UI_LOG" | head -60 | sed 's/^/  /'
  grep -E '^Display (meshes|edge copies) of (preview|preview refinement|set_marker): ' "$UI_LOG" | head -30 |
    sed 's/^/  /'
}

# 1. The drawing: inserted with File > Import, then its sketch edited.
ui_start_display
started=$(now_ms)
ui_start_app --no-native-dialogs
shown=$(now_ms)
ui_wait_idle
dialogs=$(grep -c "^Insert DXF OK at " "$UI_LOG")
ui_key alt+f
ui_sync
ui_key i
ui_type_path 'Import' "$WORK/reported-drawing.dxf"
wait_line "Insert DXF OK at " "$dialogs" 120 || ui_fail "the Insert DXF dialog did not open within 120 s"
ui_focus_dialog "$(ui_title_regex 'Insert DXF')"
ui_key Return
wait_line "Inserted reported-drawing.dxf into " 0 600 ||
  ui_fail "the reported drawing was not inserted within 600 s"
ui_focus_main
# The insert as the application logged it (mitcad#5618): from its start,
# the dialog answered, to its end, the scene refreshed.
wait_line "Insert of reported-drawing.dxf ended at " 0 60 ||
  ui_fail "the insert's end was not logged (Insert of reported-drawing.dxf ended at …)"
INSERT_START=$(sed -n 's/^Insert of reported-drawing\.dxf started at \([0-9]*\) ms since the epoch$/\1/p' "$UI_LOG" | head -1)
INSERT_END=$(sed -n 's/^Insert of reported-drawing\.dxf ended at \([0-9]*\) ms since the epoch$/\1/p' "$UI_LOG" | head -1)
[ -n "$INSERT_START" ] || ui_fail "the insert's start was not logged (Insert of reported-drawing.dxf started at …)"
LINE=$(grep -m 1 "^Inserted reported-drawing.dxf into " "$UI_LOG")
echo "ok   $LINE"
SKETCH=$(sed -n "s/^Inserted reported-drawing.dxf into \([^:]*\): .*/\1/p" <<< "$LINE")
[ -n "$SKETCH" ] || ui_fail "the reported drawing's sketch is not named: $LINE"
ui_sync
ui_wait_idle
# Once more when the double-click was taken as two clicks (as
# tools/ui-dense-dxf-test.sh does).
t=$(now_ms)
# The UI thread's wait for a processor meanwhile (mitcad#5495, as
# tools/ui-dense-dxf-test.sh reads it): its /proc schedstat's second field.
ui_thread_waited_ms() {
  local pid
  pid=$(ui_app_pid)
  awk '{ printf "%d\n", $2 / 1000000 }' "/proc/$pid/task/$pid/schedstat" 2> /dev/null
}
edit_waited_from=$(ui_thread_waited_ms)
editing=$(grep -c "^Editing sketch " "$UI_LOG")
ui_double_click_logged "Timeline $SKETCH"
if ! wait_line "Editing sketch " "$editing" 20; then
  ui_wait_idle
  t=$(now_ms)
  edit_waited_from=$(ui_thread_waited_ms)
  ui_double_click_logged "Timeline $SKETCH"
  wait_line "Editing sketch " "$editing" 300 || ui_fail "the reported drawing's sketch was not edited"
fi
ui_sync
DRAWING_EDIT_MS=$(($(now_ms) - t))
edit_waited_to=$(ui_thread_waited_ms)
DRAWING_EDIT_WAITED=0
if [ -n "$edit_waited_from" ] && [ -n "$edit_waited_to" ] && [ "$edit_waited_to" -ge "$edit_waited_from" ]; then
  DRAWING_EDIT_WAITED=$((edit_waited_to - edit_waited_from))
fi
ui_crashed && ui_fail "crashed in sketch mode"
echo "ok   $(grep "^Editing sketch " "$UI_LOG" | tail -1)"
echo "Reported times: the drawing: the window shown $((shown - started)) ms after the start," \
  "the insert $((INSERT_END - INSERT_START)) ms, sketch mode $DRAWING_EDIT_MS ms" \
  "(the UI thread waited $DRAWING_EDIT_WAITED ms of it for a processor)"
# mitcad#5495's goal: sketch mode within 3 s, less the UI thread's wait for
# a processor (a loaded machine's other work). Printed; a failure only with
# UI_DENSE_DXF_REPORTED_GOALS_FAIL=1, as the edits' goals below.
drawing_goal_missed=0
drawing_net=$((DRAWING_EDIT_MS - DRAWING_EDIT_WAITED))
if [ "$drawing_net" -le 3000 ]; then
  echo "Reported goal: the drawing's sketch mode $DRAWING_EDIT_MS ms, $drawing_net ms without the wait: met (at most 3000 ms)"
else
  echo "Reported goal: the drawing's sketch mode $DRAWING_EDIT_MS ms, $drawing_net ms without the wait: not met (at most 3000 ms)"
  drawing_goal_missed=1
fi
timing_lines "the drawing"
ui_stop_app

# 2. The design: Extrude2 and Extrude3 edited, a sketch added.
started=$(now_ms)
ui_start_app --open "$WORK/reported-design.mitcad"
shown=$(now_ms)
ui_sync
ui_wait_idle
opened=$(now_ms)
# edit_extrude name: double-clicked on the timeline until its panel shows
# with its preview and the window answers (ms in EDITED_MS), then Esc. The
# window answers first (the refresh after the last edit left can stall it
# for seconds: a double-click then came as two clicks, or before the
# first click's pick, and opened nothing); once more when the double-click
# opened nothing, timed from the second (as ui-dense-dxf's sketch edit).
edit_extrude() {
  local t editing from
  ui_wait_idle
  ui_sync
  editing=$(grep -cF " with Extrude" "$UI_LOG")
  ui_mark
  from=$UI_MARK
  t=$(now_ms)
  ui_double_click_logged "Timeline $1"
  if ! wait_text " with Extrude" "$editing" 20; then
    echo "note: the double-click on $1 opened nothing; once more"
    ui_wait_idle
    ui_sync
    sleep 0.45 # not a double-click with the clicks before
    ui_mark
    from=$UI_MARK
    t=$(now_ms)
    ui_double_click_logged "Timeline $1"
  fi
  ui_expect_new " with Extrude" "editing $1" 60
  ui_expect_new "Panel Extrude input distance at" "$1's panel" 60
  ui_wait_idle
  ui_sync
  EDITED_MS=$(($(now_ms) - t))
  local to
  to=$(wc -l < "$UI_LOG")
  # The model's own time for the edit (mitcad#5397): its jobs' (the
  # roll-back, the preview and the rest), each "Computing ... done in"
  # line's, which the window's jobs print, waited for or not.
  MODEL_MS=$(tail -n +$((from + 1)) "$UI_LOG" | grep -E '^Computing .* done in [0-9]+ ms' |
    sed -E 's/.* done in ([0-9]+) ms.*/\1/' | awk '{ sum += $1 } END { printf "%d", sum }')
  # The edit's own steps in their order (mitcad#5714): each Timing line of
  # 20 ms or more and each job's line from the double-click until the panel
  # answered, so that the ticket sees which of the window's steps (the
  # refresh, the queries, the frames) are on the edit's path.
  EDIT_STEPS=$(head -n "$to" "$UI_LOG" | tail -n +$((from + 1)) |
    grep -E '^(Timing .*: [0-9]+(\.[0-9]+)? ms|Computing .* done in [0-9]+ ms)' |
    awk '/^Computing/ { print "  " $0; next }
         { for (i = 1; i <= NF; i++) if ($(i) == "ms" || $(i) == "ms,") { v = $(i - 1); gsub(/[^0-9.]/, "", v); if (v + 0 >= 20) { print "  " $0; break } } }' |
    head -80)
  ui_mark
  ui_key Escape
  ui_expect_new "Command Extrude cancelled" "$1's edit left" 60
  ui_wait_idle
}
edit_extrude Extrude2
EXTRUDE2_MS=$EDITED_MS
EXTRUDE2_MODEL_MS=$MODEL_MS
EXTRUDE2_STEPS=$EDIT_STEPS
edit_extrude Extrude3
EXTRUDE3_MS=$EDITED_MS
EXTRUDE3_MODEL_MS=$MODEL_MS
EXTRUDE3_STEPS=$EDIT_STEPS
t=$(now_ms)
ui_create_sketch xz
ui_sync
SKETCH_MS=$(($(now_ms) - t))
ui_crashed && ui_fail "crashed in the new sketch"
echo "Reported times: the design: the window shown $((shown - started)) ms after the start," \
  "answering $((opened - started)) ms after it, Extrude2's edit $EXTRUDE2_MS ms, Extrude3's edit $EXTRUDE3_MS ms," \
  "a sketch added on XZ $SKETCH_MS ms"
# mitcad#5397's goal: an edit takes at most the model's time for it plus
# 1 s (the window's own work: the bodies drawn, the queries, the frames).
# Printed; a failure only with UI_DENSE_DXF_REPORTED_GOALS_FAIL=1, as the
# times depend on the machine's load beside the test.
goals_missed=$drawing_goal_missed
for edit in "Extrude2 $EXTRUDE2_MS $EXTRUDE2_MODEL_MS" "Extrude3 $EXTRUDE3_MS $EXTRUDE3_MODEL_MS"; do
  read -r name took model <<< "$edit"
  if [ "$took" -le $((model + 1000)) ]; then
    verdict="met"
  else
    verdict="not met"
    goals_missed=$((goals_missed + 1))
  fi
  echo "Reported goal: $name's edit $took ms, its model jobs $model ms: $verdict (at most $((model + 1000)) ms)"
done
for steps in "Extrude2:$EXTRUDE2_STEPS" "Extrude3:$EXTRUDE3_STEPS"; do
  echo "Steps of ${steps%%:*}'s edit (Timing lines of 20 ms or more and the model's jobs, in their order):"
  if [ -n "${steps#*:}" ]; then
    echo "${steps#*:}"
  fi
done
timing_lines "the design"
body_lines "the design"
if [ "$goals_missed" -gt 0 ] && [ "${UI_DENSE_DXF_REPORTED_GOALS_FAIL:-0}" = 1 ]; then
  ui_fail "$goals_missed goal(s) not met: an edit over the model's time plus 1 s, or the drawing's sketch mode over 3 s (Reported goal lines above)"
fi
ui_finish "the reporter's drawing and design timed in the window (Reported times above)"
