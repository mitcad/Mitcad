#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/files app/OcctViewer.cpp app/view/SketchEntityBatch.cpp app/MainWindowVisibility.cpp app/view/ViewEdges.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/commands/ExtrudeCommands.cpp app/commands/SketchCurvePicks.cpp app/framework/DisplayMeshes.cpp geometry/src/smooth_seams.cpp app/browser/DocumentSnapshot.cpp app/commands/CommandSupport.cpp core/model/src/document/profile_hashes.rs app/MainWindowBrowserCurves.cpp core/model-api/src/sketch_curves.rs core/model-base/src/topo.rs app/MainWindowRollReads.cpp app/framework/RollReads.cpp app/framework/ProfileFaces.cpp
# check-all sources: app/commands/EmbossCommands.cpp app/commands/ProfilePicks.cpp core/model/src/features/emboss.rs core/sketch/src/outlines.rs geometry/src/extrude.cpp tools/cli/dense-dxf-timing-test.py
# check-all alone: it is run for the times of its stages
# The reporters' files of GitHub mitcad/Mitcad#1285 and #1836 in the
# window, each stage timed, when the private test files have them
# (MITCAD_MITCAD_REPORTED; never committed; each report's part is skipped
# without its folder and fails when the folder has not its files).
#
# GitHub #1285 (mitcad#5257, a follow-up of mitcad#4966 and mitcad#4885;
# github-1285/: the archives 9be7d92b and 433afb75 found by their content
# ids, the first 8 hex digits of their SHA-256, and in them the dense
# drawing b04f337f and the design f54dc519):
#   - the drawing inserted into a new sketch of an empty design with
#     File > Import (the Insert DXF dialog's defaults; --open opens a DXF
#     file as a drawing since mitcad#4736, mitcad#5618): the window shown,
#     the insert (from its logged start, the dialog answered, to its logged
#     end), and sketch mode (the sketch edited from the timeline, until the
#     window answers);
#   - the design opened: Extrude2 and Extrude3 each edited from the
#     timeline (until its panel and preview are shown and the window
#     answers; then Esc), and a sketch added on XZ.
# GitHub #1836 (mitcad#5889; github-1836/: the drawing ba2b318e, a .dxf or
# in a .zip, 458 closed polylines of 28167 vertices nested up to six deep,
# without a unit):
#   - the drawing inserted as above, the Insert DXF dialog's unit set to
#     inches (the reported plate's size): exactly its 28167 curves, 28171
#     points and 458 profiles; the insert, the window's answer after it and
#     sketch mode timed;
#   - with UI_DENSE_DXF_REPORTED_RAISES=1 only (the raises are minutes of
#     the model's work, mitcad#5889), the steps below:
#   - the designs tools/cli/dense-dxf-timing-test.py makes of it
#     (--designs-1836: a plate under the drawing, and its outline set
#     raised by Emboss on the plate's top face), whose model stages it
#     prints;
#   - the plate design opened, the drawing's sketch picked whole on the
#     timeline and Extrude started: its 271 profiles of the outline set
#     taken (the pick), 1 mm typed, Join chosen by itself and previewed
#     (the preview), OK (the compute); then that Extrude2 edited from the
#     timeline;
#   - the Emboss design opened and Emboss1 edited from the timeline (its 271
#     profiles come with the edit: Emboss's Profiles take no whole sketch,
#     so mitcad-cli makes its raise);
#   - each of those two edits left with Esc, then the depth edited
#     (mitcad#6234): the feature opened again, 2 mm typed and previewed, OK,
#     the bodies computed;
#   - each step's time beside its model jobs' ("Reported stage: ..."), with
#     what the window took beyond them and its steps;
#   - those two designs in the window only for a raise the model alone (the
#     designs' stage) makes within a minute times MITCAD_TEST_TIME_SCALE,
#     else a goal not met: the window's steps would each wait for it again.
#     UI_DENSE_DXF_REPORTED_RAISE_LIMIT_S=<seconds> sets another limit than
#     the minute, for a run by hand that is to time them all the same.
#     The raises' kernel phases (MITCAD_BOOLEAN_TRACE) are printed with
#     the designs' stages.
# Every time is printed ("Reported times: ..."), with each run's Timing
# lines of 100 ms or more (frames from 1 s), so that the ticket records
# them; there are no limits here (tools/ui-dense-dxf-test.sh has them for
# the generated drawing): the test fails only when a stage does not
# happen. Each edit is set against its model jobs' time plus 1 s
# (mitcad#5397, "Reported goal: ..."; an edit of GitHub #1836's raises plus
# 1 s times MITCAD_TEST_TIME_SCALE), and the drawing's sketch mode against
# 3 s less the time the UI thread waited for a processor (mitcad#5495);
# GitHub #1836's insert against 10 s, sketch mode against 3 s and each
# answer of the window after a step against 1 s, each times
# MITCAD_TEST_TIME_SCALE (mitcad#5889); a failure only with
# UI_DENSE_DXF_REPORTED_GOALS_FAIL=1. The design's bodies set aside, shown
# again or drawn anew, and each slow body's drawing steps ("Timing body
# drawn"), are printed too (mitcad#5492), with the edge copies' own steps,
# the profiles query's parts in the model and what a slow frame swap waited
# for (mitcad#5649), and each edit's own steps in their order, from 20 ms,
# with its model jobs (mitcad#5714). Extrude2's edit must take what its
# refresh reads (the snapshot, the dense sketch with its entities' shapes,
# its profiles' faces) from its roll-back's job, not on the window's thread
# (mitcad#5714): a failure when it does not. What each edit's cut removes
# (the red of its preview) is printed with its time and parts (mitcad#6499),
# and Extrude2's must come from what the body shares with the cut's tool: a
# failure when it takes a cut of the whole bodies, whose 772 outline walls lie
# on each other. Extrude2's edit in all is set against 1500 ms (times
# MITCAD_TEST_TIME_SCALE), printed as the other goals.
#
# Runs headless on Xvfb (see ui-test-lib.sh). The files are unpacked into
# UI_DENSE_DXF_REPORTED_WORK (build/ui-dense-dxf-reported by default).
# Usage: tools/ui-dense-dxf-reported-test.sh
# By hand, with GitHub #1836's raises however long the model takes for them:
#   UI_DENSE_DXF_REPORTED_RAISES=1 UI_DENSE_DXF_REPORTED_RAISE_LIMIT_S=300 \
#     tools/ui-dense-dxf-reported-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2

export MITCAD_LOG_TIMING=1
# As a user runs it: without the UI tests' logs of pick places and volumes.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES
# The window of the design may come only once it is computed.
export UI_WINDOW_WAIT=${UI_WINDOW_WAIT:-600}
# Work folder in the build tree, large files: the unpacked reports and the designs
# made of them, 79 MB.
WORK=${UI_DENSE_DXF_REPORTED_WORK:-$here/../build/ui-dense-dxf-reported}
mkdir -p "$WORK/unpacked" "$WORK/unpacked-1836"
# Without the lock of a run stopped while reported-design.mitcad was open
# (mitcad#6030).
ui_clear_design_locks "$WORK"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# GitHub #1285's files.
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
HAVE_1285=1
if [ -z "$DRAWING" ] || [ -z "$DESIGN" ]; then
  # The test files have the report's folder: files not found there are a
  # failure, not a skip, so that the test cannot pass unseen when the
  # archives are renamed or replaced.
  if [ -n "$(find "$reported" -maxdepth 1 -type f -name '*.zip' 2> /dev/null)" ]; then
    ui_fail "the test files' folder of the report holds not both the drawing b04f337f and the design f54dc519"
  fi
  echo "skip the reported files of the private test files (MITCAD_MITCAD_REPORTED/github-1285)"
  HAVE_1285=0
fi

# GitHub #1836's drawing: a .dxf of the folder, or one in a .zip of it.
reported_1836="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-1836"
for candidate in "$reported_1836"/*.zip; do
  [ -f "$candidate" ] || continue
  (cd "$WORK/unpacked-1836" && cmake -E tar xf "$candidate") || ui_fail "a reported archive of github-1836 was not unpacked"
done
DRAWING_1836=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = ba2b318e ] && DRAWING_1836=$candidate
done < <(find "$reported_1836" "$WORK/unpacked-1836" -type f -iname '*.dxf' -not -path '*__MACOSX*' 2> /dev/null | sort)
HAVE_1836=1
if [ -z "$DRAWING_1836" ]; then
  if [ -n "$(find "$reported_1836" -maxdepth 1 -type f \( -iname '*.dxf' -o -iname '*.zip' \) 2> /dev/null)" ]; then
    ui_fail "the test files' folder github-1836 holds no drawing ba2b318e"
  fi
  echo "skip the reported drawing of the private test files (MITCAD_MITCAD_REPORTED/github-1836)"
  HAVE_1836=0
fi
if [ "$HAVE_1285" = 0 ] && [ "$HAVE_1836" = 0 ]; then
  echo "skipped: neither report's files are here (MITCAD_MITCAD_REPORTED/github-1285 and github-1836)"
  exit 77
fi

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
# wait_computed seconds: until every model job the window started has
# ended (ui_wait_idle waits 60 s at most; a reported drawing's job can take
# longer).
wait_computed() {
  local i started ended
  for i in $(seq 1 $(($1 * 5))); do
    started=$(grep -c 'Computing .* started$' "$UI_LOG")
    ended=$(grep -cE 'Computing .* (done in|cancelled after) [0-9]+ ms' "$UI_LOG")
    [ "$started" -le "$ended" ] && return 0
    ui_crashed && return 1
    sleep 0.2
  done
  echo "note: the app was still computing after $1 s"
}
# answer_ms: how long the window takes to answer the sync key now (ms).
answer_ms() {
  local t
  t=$(now_ms)
  ui_sync
  echo $(($(now_ms) - t))
}
# timing_lines what: the run's Timing lines of 100 ms or more (frames of
# 1 s or more), as tools/ui-dense-dxf-test.sh prints them.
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
# The UI thread's wait for a processor (mitcad#5495, as
# tools/ui-dense-dxf-test.sh reads it): its /proc schedstat's second field.
ui_thread_waited_ms() {
  local pid
  pid=$(ui_app_pid)
  awk '{ printf "%d\n", $2 / 1000000 }' "/proc/$pid/task/$pid/schedstat" 2> /dev/null
}
# waited_between from to: the UI thread's wait between two readings, 0
# when one is missing.
waited_between() {
  if [ -n "$1" ] && [ -n "$2" ] && [ "$2" -ge "$1" ]; then
    echo $(($2 - $1))
  else
    echo 0
  fi
}
# stage_begin, stage_end: a step of the window timed between them
# (mitcad#6234), as STAGE_MS, with its model jobs' time in STAGE_MODEL_MS
# (a cancelled job's too: it kept the model busy until it stopped), the UI
# thread's wait for a processor in STAGE_WAITED and, in STAGE_STEPS, its
# Timing lines of 20 ms or more and its jobs' lines in their order. The
# caller waits for what ends the step before stage_end. A job that computes
# already when the step begins (STAGE_JOBS_BEFORE: Extrude's preview at its
# default distance, started by the pick, while a distance is typed) is in
# STAGE_MODEL_MS with its whole time, as the log has no other; stage_print
# says so (mitcad#6360).
stage_begin() {
  local started ended
  STAGE_FROM=$(wc -l < "$UI_LOG")
  started=$(head -n "$STAGE_FROM" "$UI_LOG" | grep -c 'Computing .* started$')
  ended=$(head -n "$STAGE_FROM" "$UI_LOG" | grep -cE 'Computing .* (done in|cancelled after) [0-9]+ ms')
  STAGE_JOBS_BEFORE=$((started > ended ? started - ended : 0))
  STAGE_WAITED_FROM=$(ui_thread_waited_ms)
  STAGE_START=$(now_ms)
}
stage_end() {
  local waited_to lines
  STAGE_MS=$(($(now_ms) - STAGE_START))
  waited_to=$(ui_thread_waited_ms)
  STAGE_WAITED=$(waited_between "$STAGE_WAITED_FROM" "$waited_to")
  lines=$(tail -n +$((STAGE_FROM + 1)) "$UI_LOG" |
    grep -E '^(Timing .*: [0-9]+(\.[0-9]+)? ms|Computing .* (done in|cancelled after) [0-9]+ ms)')
  STAGE_MODEL_MS=$(sed -nE 's/^Computing .* (done in|cancelled after) ([0-9]+) ms.*/\2/p' <<< "$lines" |
    awk '{ sum += $1 } END { printf "%d", sum }')
  STAGE_STEPS=$(awk '/^Computing/ { print "  " $0; next }
    { for (i = 1; i <= NF; i++) if ($(i) == "ms" || $(i) == "ms,") { v = $(i - 1); gsub(/[^0-9.]/, "", v); if (v + 0 >= 20) { print "  " $0; break } } }' \
    <<< "$lines" | head -80)
}
# stage_print what: the step stage_end timed: its time, its model jobs' and
# what the window took beyond them, then its steps.
stage_print() {
  echo "Reported stage: $1: $STAGE_MS ms, its model jobs $STAGE_MODEL_MS ms," \
    "the window beyond them $((STAGE_MS - STAGE_MODEL_MS)) ms" \
    "(the UI thread waited $STAGE_WAITED ms for a processor)"
  if [ "$STAGE_JOBS_BEFORE" -gt 0 ]; then
    echo "  note: $STAGE_JOBS_BEFORE model job(s) of an earlier step still computed when this one began, counted whole:" \
      "the window took more beyond the jobs than said"
  fi
  if [ -n "$STAGE_STEPS" ]; then
    echo "$STAGE_STEPS"
  fi
}
goals_missed=0
# goal what took_ms waited_ms limit_ms: a goal printed, met by the time less
# the UI thread's wait for a processor; a miss counted.
goal() {
  local net=$(($2 - $3))
  if [ "$net" -le "$4" ]; then
    echo "Reported goal: $1 $2 ms, $net ms without the wait: met (at most $4 ms)"
  else
    echo "Reported goal: $1 $2 ms, $net ms without the wait: not met (at most $4 ms)"
    goals_missed=$((goals_missed + 1))
  fi
}

# insert_drawing file unit label [curves points profiles]: the drawing
# inserted with File > Import into a new sketch of an empty design (the
# Insert DXF dialog's unit set when not mm), then its sketch edited from the
# timeline. Sets INSERT_MS, INSERT_WAITED, INSERT_ANSWER_MS, SHOWN_MS,
# DRAWING_EDIT_MS, DRAWING_EDIT_WAITED and DRAWING_SKETCH; with the counts,
# the insert's log line must name exactly them.
insert_drawing() {
  local file=$1 unit=$2 label=$3 base started shown dialogs line t editing from_waited to_waited
  local insert_waited_from insert_waited_to
  base=$(basename "$file")
  started=$(now_ms)
  ui_start_app --no-native-dialogs
  shown=$(now_ms)
  ui_wait_idle
  dialogs=$(grep -c "^Insert DXF OK at " "$UI_LOG")
  ui_key alt+f
  ui_sync
  ui_key i
  ui_type_path 'Import' "$file"
  wait_line "Insert DXF OK at " "$dialogs" 120 || ui_fail "the Insert DXF dialog did not open within 120 s"
  if [ "$unit" != mm ]; then
    # The unit of a drawing without one (mitcad#5889): mm, cm, m, in, ft.
    local downs
    case $unit in
    cm) downs=1 ;;
    m) downs=2 ;;
    in) downs=3 ;;
    ft) downs=4 ;;
    *) ui_fail "no unit $unit in the Insert DXF dialog" ;;
    esac
    ui_mark
    ui_click_logged "Insert DXF unit"
    ui_sync
    xdotool key --delay 80 --repeat "$downs" Down
    ui_key Return
    ui_expect_new "Insert DXF unit chosen: $unit" "the drawing read in $unit" 20
  fi
  ui_focus_dialog "$(ui_title_regex 'Insert DXF')"
  insert_waited_from=$(ui_thread_waited_ms)
  ui_key Return
  wait_line "Inserted $base into " 0 600 ||
    ui_fail "the reported drawing $label was not inserted within 600 s"
  insert_waited_to=$(ui_thread_waited_ms)
  INSERT_ANSWER_MS=$(answer_ms)
  ui_focus_main
  # The insert as the application logged it (mitcad#5618): from its start,
  # the dialog answered, to its end, the scene refreshed.
  wait_line "Insert of $base ended at " 0 60 ||
    ui_fail "the insert's end was not logged (Insert of $base ended at …)"
  local insert_start insert_end
  insert_start=$(sed -n "s/^Insert of ${base//./\\.} started at \([0-9]*\) ms since the epoch$/\1/p" "$UI_LOG" | head -1)
  insert_end=$(sed -n "s/^Insert of ${base//./\\.} ended at \([0-9]*\) ms since the epoch$/\1/p" "$UI_LOG" | head -1)
  [ -n "$insert_start" ] || ui_fail "the insert's start was not logged (Insert of $base started at …)"
  INSERT_MS=$((insert_end - insert_start))
  INSERT_WAITED=$(waited_between "$insert_waited_from" "$insert_waited_to")
  line=$(grep -m 1 "^Inserted $base into " "$UI_LOG")
  echo "ok   $line"
  if [ $# -ge 6 ]; then
    case $line in
    *": $4 curves, $5 points, 0 texts, $6 profiles"*) echo "ok   $label: exactly its $4 curves, $5 points and $6 profiles" ;;
    *) ui_fail "$label: $4 curves, $5 points and $6 profiles expected: $line" ;;
    esac
  fi
  DRAWING_SKETCH=$(sed -n "s/^Inserted ${base//./\\.} into \([^:]*\): .*/\1/p" <<< "$line")
  [ -n "$DRAWING_SKETCH" ] || ui_fail "the reported drawing's sketch is not named: $line"
  ui_sync
  ui_wait_idle
  # Once more when the double-click was taken as two clicks (as
  # tools/ui-dense-dxf-test.sh does).
  t=$(now_ms)
  from_waited=$(ui_thread_waited_ms)
  editing=$(grep -c "^Editing sketch " "$UI_LOG")
  ui_double_click_logged "Timeline $DRAWING_SKETCH"
  if ! wait_line "Editing sketch " "$editing" 20; then
    ui_wait_idle
    t=$(now_ms)
    from_waited=$(ui_thread_waited_ms)
    ui_double_click_logged "Timeline $DRAWING_SKETCH"
    wait_line "Editing sketch " "$editing" 300 || ui_fail "the reported drawing's sketch was not edited"
  fi
  ui_sync
  DRAWING_EDIT_MS=$(($(now_ms) - t))
  to_waited=$(ui_thread_waited_ms)
  DRAWING_EDIT_WAITED=$(waited_between "$from_waited" "$to_waited")
  ui_crashed && ui_fail "crashed in sketch mode"
  echo "ok   $(grep "^Editing sketch " "$UI_LOG" | tail -1)"
  SHOWN_MS=$((shown - started))
}

# edit_feature name command input: the feature double-clicked on the
# timeline until its panel (its input field logged) shows with its preview
# and the window answers (ms in EDITED_MS, the model jobs' in MODEL_MS, the
# steps in EDIT_STEPS, the UI thread's wait for a processor in
# EDIT_WAITED, what its refresh took from the roll-back's job in
# EDIT_ROLL, the time of what its cut removes in EDIT_REMOVED), then Esc.
# The window answers first (the refresh after the last edit left can stall
# it for seconds: a double-click then came as two
# clicks, or before the first click's pick, and opened nothing); once more
# when the double-click opened nothing, timed from the second (as
# ui-dense-dxf's sketch edit).
edit_feature() {
  open_edit "$1" "$2" "$3"
  ui_mark
  ui_key Escape
  ui_expect_new "Command $2 cancelled" "$1's edit left" 60
  ui_wait_idle
  wait_computed 600
}
# open_edit name command input: edit_feature's opening of the feature, timed
# (EDITED_MS, MODEL_MS, EDIT_STEPS, EDIT_WAITED, EDIT_ROLL and
# EDIT_REMOVED); the panel stays open.
open_edit() {
  local t editing from waited_from waited_to
  ui_wait_idle
  wait_computed 600
  ui_sync
  editing=$(grep -cF " with $2" "$UI_LOG")
  ui_mark
  from=$UI_MARK
  t=$(now_ms)
  waited_from=$(ui_thread_waited_ms)
  ui_double_click_logged "Timeline $1"
  if ! wait_text " with $2" "$editing" 20; then
    echo "note: the double-click on $1 opened nothing; once more"
    ui_wait_idle
    ui_sync
    sleep 0.45 # not a double-click with the clicks before
    ui_mark
    from=$UI_MARK
    t=$(now_ms)
    waited_from=$(ui_thread_waited_ms)
    ui_double_click_logged "Timeline $1"
  fi
  ui_expect_new " with $2" "editing $1" 60
  ui_expect_new "Panel $2 input $3 at" "$1's panel" 60
  ui_wait_idle
  wait_computed 600
  ui_sync
  EDITED_MS=$(($(now_ms) - t))
  waited_to=$(ui_thread_waited_ms)
  EDIT_WAITED=$(waited_between "$waited_from" "$waited_to")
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
  # What the refresh after the roll-back took from its job (mitcad#5714).
  EDIT_ROLL=$(head -n "$to" "$UI_LOG" | tail -n +$((from + 1)) |
    sed -n 's/^Refresh after [a-z_]* took from its job: //p' | awk 'NR == 1')
  # The time of the material its preview marks red, with its parts, and the
  # kernel's own line of it when that was needed (mitcad#6499).
  EDIT_REMOVED=$(head -n "$to" "$UI_LOG" | tail -n +$((from + 1)) | sed -n '/^Timing removed material/p')
}
edit_extrude() { edit_feature "$1" Extrude distance; }
# edit_depth name command input value: the feature opened from the timeline,
# the value typed into its input and previewed, OK and the bodies computed
# (mitcad#6234), each step printed with its model jobs. The opening and OK
# are set against their jobs' time plus 1 s (times MITCAD_TEST_TIME_SCALE,
# mitcad#6360); the preview's time holds the typing too (its share printed),
# so it has no such goal.
edit_depth() {
  local typed over=$((1000 * TIME_SCALE))
  open_edit "$1" "$2" "$3"
  edit_goal "1836: $1 (opened for its depth)" "$EDITED_MS" "$MODEL_MS" "$EDIT_WAITED" "$over"
  edit_steps "1836: $1 (opened for its depth)" "$EDIT_STEPS"
  ui_mark
  stage_begin
  ui_type_in "Panel $2 input $3" "$4"
  typed=$(($(now_ms) - STAGE_START))
  ui_expect_new "Preview $2: ok" "$1 previewed at $4" 600
  wait_computed 600
  ui_sync
  stage_end
  stage_print "1836: $1's $4 typed ($typed ms) and previewed"
  ui_focus_main
  ui_mark
  stage_begin
  ui_key Return
  ui_expect_new_start "Edited F" "$1 edited to $4" 600
  wait_computed 600
  ui_sync
  stage_end
  ui_crashed && ui_fail "crashed after $1's edit"
  stage_print "1836: $1's $4, OK to the bodies computed"
  edit_goal "1836: $1 (OK of $4)" "$STAGE_MS" "$STAGE_MODEL_MS" "$STAGE_WAITED" "$over"
}
# edit_goal name took model [waited [over]]: mitcad#5397's goal, an edit
# takes at most the model's time for it plus 1 s, or plus over ms (the
# window's own work: the bodies drawn, the queries, the frames), less the UI
# thread's wait for a processor when given.
edit_goal() {
  local net=$(($2 - ${4:-0})) limit=$(($3 + ${5:-1000}))
  if [ "$net" -le "$limit" ]; then
    echo "Reported goal: $1's edit $2 ms${4:+, $net ms without the wait}, its model jobs $3 ms: met (at most $limit ms)"
  else
    echo "Reported goal: $1's edit $2 ms${4:+, $net ms without the wait}, its model jobs $3 ms: not met (at most $limit ms)"
    goals_missed=$((goals_missed + 1))
  fi
}
# edit_steps name steps: an edit's steps, as edit_feature kept them.
edit_steps() {
  echo "Steps of $1's edit (Timing lines of 20 ms or more and the model's jobs, in their order):"
  if [ -n "$2" ]; then
    echo "$2"
  fi
}

reported_1285() {
  # Under names of their own (the log names the drawing by its file).
  cp "$DRAWING" "$WORK/reported-drawing.dxf"
  cp "$DESIGN" "$WORK/reported-design.mitcad"

  # 1. The drawing: inserted with File > Import, then its sketch edited.
  insert_drawing "$WORK/reported-drawing.dxf" mm "GitHub #1285's drawing"
  echo "Reported times: the drawing: the window shown $SHOWN_MS ms after the start," \
    "the insert $INSERT_MS ms, sketch mode $DRAWING_EDIT_MS ms" \
    "(the UI thread waited $DRAWING_EDIT_WAITED ms of it for a processor)"
  # mitcad#5495's goal: sketch mode within 3 s, less the UI thread's wait
  # for a processor (a loaded machine's other work). Printed; a failure
  # only with UI_DENSE_DXF_REPORTED_GOALS_FAIL=1, as the edits' goals below.
  goal "the drawing's sketch mode" "$DRAWING_EDIT_MS" "$DRAWING_EDIT_WAITED" 3000
  timing_lines "the drawing"
  ui_stop_app

  # 2. The design: Extrude2 and Extrude3 edited, a sketch added.
  local started shown opened t sketch_ms
  started=$(now_ms)
  ui_start_app --open "$WORK/reported-design.mitcad"
  shown=$(now_ms)
  ui_sync
  ui_wait_idle
  opened=$(now_ms)
  edit_extrude Extrude2
  local extrude2_ms=$EDITED_MS extrude2_model_ms=$MODEL_MS extrude2_steps=$EDIT_STEPS extrude2_roll=$EDIT_ROLL
  local extrude2_removed=$EDIT_REMOVED
  # Its sketch is shown for the edit's time: read, its entities' shapes and
  # its profiles' faces made in the roll-back's job (mitcad#5714).
  local taken='^the snapshot, [1-9][0-9]* sketches with [1-9][0-9]* entities, [1-9][0-9]* profile faces$'
  if [[ $extrude2_roll =~ $taken ]]; then
    echo "ok   Extrude2's edit took from its roll-back's job: $extrude2_roll"
  else
    ui_fail "Extrude2's edit read its scene on the window's thread, not in its roll-back's job: ${extrude2_roll:-nothing taken}"
  fi
  # What it removes: what the frame shares with the cut's tool, without a cut
  # of the frame by what is left of it (mitcad#6499). One line, the model's:
  # a line of the kernel's before it says that the tool alone did not do.
  local shared='^Timing removed material: .* share of the tool [0-9.]+ ms \(gave 1 of 1\), .* cut of the whole bodies [0-9.]+ ms \(gave 0 of 0\)$'
  if [[ $extrude2_removed =~ $shared ]]; then
    echo "ok   Extrude2's removed material is what the body shares with its tool: $extrude2_removed"
  else
    ui_fail "Extrude2's removed material was not worked out from its tool alone: ${extrude2_removed:-no line of its time}"
  fi
  edit_extrude Extrude3
  local extrude3_ms=$EDITED_MS extrude3_model_ms=$MODEL_MS extrude3_steps=$EDIT_STEPS
  echo "Extrude3's removed material: ${EDIT_REMOVED:-no line of its time}"
  t=$(now_ms)
  ui_create_sketch xz
  ui_sync
  sketch_ms=$(($(now_ms) - t))
  ui_crashed && ui_fail "crashed in the new sketch"
  echo "Reported times: the design: the window shown $((shown - started)) ms after the start," \
    "answering $((opened - started)) ms after it, Extrude2's edit $extrude2_ms ms, Extrude3's edit $extrude3_ms ms," \
    "a sketch added on XZ $sketch_ms ms"
  # Printed; a failure only with UI_DENSE_DXF_REPORTED_GOALS_FAIL=1, as the
  # times depend on the machine's load beside the test.
  edit_goal Extrude2 "$extrude2_ms" "$extrude2_model_ms"
  edit_goal Extrude3 "$extrude3_ms" "$extrude3_model_ms"
  # mitcad#6499's goal: the whole edit, its model jobs included.
  goal "Extrude2's edit in all" "$extrude2_ms" 0 $((1500 * TIME_SCALE))
  edit_steps Extrude2 "$extrude2_steps"
  edit_steps Extrude3 "$extrude3_steps"
  # The selection's dashed lines drawn ahead (mitcad#5714): then the frame
  # of Extrude2's timeline click above makes no shader program.
  echo "Looks drawn ahead: $(grep -c '^View looks drawn ahead: ' "$UI_LOG") time(s)"
  timing_lines "the design"
  body_lines "the design"
  ui_stop_app
}

reported_1836() {
  local scale_goal_insert=$((10000 * TIME_SCALE)) scale_goal_edit=$((3000 * TIME_SCALE))
  local scale_goal_answer=$((1000 * TIME_SCALE))
  # Under a name of its own (the log names the drawing by its file).
  cp "$DRAWING_1836" "$WORK/reported-1836-drawing.dxf"

  # 1. The drawing inserted in inches, its sketch edited.
  insert_drawing "$WORK/reported-1836-drawing.dxf" in "GitHub #1836's drawing" 28167 28171 458
  echo "Reported times 1836: the drawing: the window shown $SHOWN_MS ms after the start," \
    "the insert $INSERT_MS ms (the UI thread waited $INSERT_WAITED ms of its wait for a processor)," \
    "the window's answer after it $INSERT_ANSWER_MS ms, sketch mode $DRAWING_EDIT_MS ms" \
    "(the UI thread waited $DRAWING_EDIT_WAITED ms of it for a processor)"
  goal "1836: the insert" "$INSERT_MS" "$INSERT_WAITED" "$scale_goal_insert"
  goal "1836: the window's answer after the insert" "$INSERT_ANSWER_MS" 0 "$scale_goal_answer"
  goal "1836: the drawing's sketch mode" "$DRAWING_EDIT_MS" "$DRAWING_EDIT_WAITED" "$scale_goal_edit"
  timing_lines "GitHub #1836's drawing"
  ui_stop_app

  # The raises only on request (minutes of the model's work, mitcad#5889:
  # tools/cli/dense-dxf-timing-test.py --raises-1836 times the Extrude Join
  # raise in the model, --raises-1836-all both).
  if [ "${UI_DENSE_DXF_REPORTED_RAISES:-0}" != 1 ]; then
    echo "skip GitHub #1836's raises by Extrude and Emboss (on request: UI_DENSE_DXF_REPORTED_RAISES=1)"
    return 0
  fi

  # 2. The designs of the drawing, made by mitcad-cli (their model stages
  # printed).
  local designs="$WORK/designs-1836"
  mkdir -p "$designs"
  python3 "$here/cli/dense-dxf-timing-test.py" --cli "$cli" --work "$designs" \
    --designs-1836 "$WORK/reported-1836-drawing.dxf" > "$designs/designs.log" 2>&1 || {
    tail -60 "$designs/designs.log"
    ui_fail "mitcad-cli did not make the designs of GitHub #1836's drawing"
  }
  echo "Model stages of GitHub #1836's designs (mitcad-cli), with the raises' kernel phases:"
  grep -E '^(stage |  evaluated: |phases of |  (extrude|boolean)-trace: )' "$designs/designs.log" | sed 's/^/  /'
  local plate emboss
  plate=$(sed -n 's/^design plate: //p' "$designs/designs.log")
  emboss=$(sed -n 's/^design emboss: //p' "$designs/designs.log")
  [ -f "$plate" ] && [ -f "$emboss" ] || ui_fail "the plate and Emboss designs were not made: $plate, $emboss"
  cp -f "$plate" "$WORK/reported-1836-plate.mitcad"
  cp -f "$emboss" "$WORK/reported-1836-emboss.mitcad"
  # The model's own time for each raise (mitcad-cli's stage): the window's
  # steps of a raise the model alone takes longer than a minute for (times
  # MITCAD_TEST_TIME_SCALE) are not run, as each would wait that long more
  # than once (the preview, OK, the edit: bundle-dev-1174 waited for the
  # preview 300 s and gave up). Their goals are then not met.
  # A run by hand can give another limit than the minute (mitcad#6234).
  local model_limit=$((${UI_DENSE_DXF_REPORTED_RAISE_LIMIT_S:-60} * 1000 * TIME_SCALE)) extrude_model emboss_model
  extrude_model=$(sed -n 's/^stage .*the outline set raised by Extrude2 (Join): \([0-9]*\) ms.*/\1/p' "$designs/designs.log")
  emboss_model=$(sed -n 's/^stage .*the outline set raised by Emboss1 (Raise): \([0-9]*\) ms.*/\1/p' "$designs/designs.log")
  [ -n "$extrude_model" ] && [ -n "$emboss_model" ] ||
    ui_fail "mitcad-cli printed no time of the raises by Extrude and Emboss"

  if [ "$extrude_model" -gt "$model_limit" ]; then
    echo "Reported goal: 1836: Extrude of the outline set in the window: not run, the model alone takes" \
      "$extrude_model ms to raise it: not met (the window's steps are timed from at most $model_limit ms)"
    goals_missed=$((goals_missed + 1))
  else
    plate_window_1836
  fi
  if [ "$emboss_model" -gt "$model_limit" ]; then
    echo "Reported goal: 1836: Emboss1's edit in the window: not run, the model alone takes" \
      "$emboss_model ms to raise the outline set: not met (the window's steps are timed from at most $model_limit ms)"
    goals_missed=$((goals_missed + 1))
  else
    emboss_window_1836
  fi
}

# GitHub #1836's plate design: the drawing's outline set extruded onto it in
# the window, then that extrusion edited.
plate_window_1836() {
  local scale_goal_answer=$((1000 * TIME_SCALE))
  local started shown opened opened_answer pick_ms preview_ms compute_ms
  local pick_answer preview_answer compute_answer
  started=$(now_ms)
  ui_start_app --open "$WORK/reported-1836-plate.mitcad"
  shown=$(now_ms)
  ui_sync
  ui_wait_idle
  wait_computed 600
  opened=$(now_ms)
  opened_answer=$(answer_ms)
  ui_focus_main
  # The whole sketch picked on its timeline cell (mitcad#2194: Extrude
  # takes its outline set), then Extrude by its key.
  ui_click_logged "Timeline Sketch1"
  ui_sync
  ui_wait_idle
  ui_mark
  stage_begin
  ui_command "Extrude"
  ui_expect_new "Extrude Profiles: 271 profile" "the drawing's outline set taken (271 profiles)" 300
  ui_sync
  stage_end
  pick_ms=$STAGE_MS
  pick_answer=$(answer_ms)
  stage_print "1836: Extrude: the whole sketch picked"
  grep -F "Profiles: the whole sketch Sketch1 taken as" "$UI_LOG" | tail -1 | sed 's/^/ok   /'
  ui_mark
  stage_begin
  ui_type_in "Panel Extrude input distance" "1 mm"
  ui_expect_new "Extrude: automatic Operation = Join" "Join chosen on the plate's face" 300
  ui_expect_new "Preview Extrude: ok" "the join previewed" 600
  wait_computed 600
  ui_sync
  stage_end
  preview_ms=$STAGE_MS
  preview_answer=$(answer_ms)
  stage_print "1836: Extrude: 1 mm typed and previewed"
  ui_focus_main
  ui_mark
  stage_begin
  ui_key Return
  ui_expect_new "Added extrude (Join), distance 1" "the outline set joined to the plate" 600
  wait_computed 600
  ui_sync
  stage_end
  compute_ms=$STAGE_MS
  compute_answer=$(answer_ms)
  stage_print "1836: Extrude: OK to the bodies computed"
  ui_crashed && ui_fail "crashed after the extrusion"
  edit_extrude Extrude2
  local extrude_ms=$EDITED_MS extrude_model_ms=$MODEL_MS extrude_steps=$EDIT_STEPS extrude_waited=$EDIT_WAITED
  echo "Reported times 1836: the plate design: the window shown $((shown - started)) ms after the start," \
    "answering $((opened - started)) ms after it (the answer then $opened_answer ms);" \
    "Extrude: the pick of the whole sketch $pick_ms ms (the answer after it $pick_answer ms)," \
    "1 mm typed to its preview $preview_ms ms (the answer after it $preview_answer ms)," \
    "OK to the bodies computed $compute_ms ms (the answer after it $compute_answer ms)," \
    "Extrude2's edit $extrude_ms ms"
  goal "1836: the window's answer after the pick" "$pick_answer" 0 "$scale_goal_answer"
  goal "1836: the window's answer after the preview" "$preview_answer" 0 "$scale_goal_answer"
  goal "1836: the window's answer after the compute" "$compute_answer" 0 "$scale_goal_answer"
  edit_goal "1836: Extrude2" "$extrude_ms" "$extrude_model_ms" "$extrude_waited" "$scale_goal_answer"
  edit_steps "1836: Extrude2" "$extrude_steps"
  edit_depth Extrude2 Extrude distance "2 mm"
  timing_lines "GitHub #1836's plate design"
  body_lines "GitHub #1836's plate design"
  ui_stop_app
}

# GitHub #1836's Emboss design: Emboss1 edited and left, then its depth
# edited.
emboss_window_1836() {
  local scale_goal_answer=$((1000 * TIME_SCALE))
  local started shown opened
  started=$(now_ms)
  ui_start_app --open "$WORK/reported-1836-emboss.mitcad"
  shown=$(now_ms)
  ui_sync
  ui_wait_idle
  wait_computed 600
  opened=$(now_ms)
  edit_feature Emboss1 Emboss depth
  local emboss_ms=$EDITED_MS emboss_model_ms=$MODEL_MS emboss_steps=$EDIT_STEPS emboss_waited=$EDIT_WAITED
  local emboss_answer
  emboss_answer=$(answer_ms)
  echo "Reported times 1836: the Emboss design: the window shown $((shown - started)) ms after the start," \
    "answering $((opened - started)) ms after it, Emboss1's edit $emboss_ms ms" \
    "(the answer after it was left $emboss_answer ms)"
  goal "1836: the window's answer after Emboss1's edit" "$emboss_answer" 0 "$scale_goal_answer"
  edit_goal "1836: Emboss1" "$emboss_ms" "$emboss_model_ms" "$emboss_waited" "$scale_goal_answer"
  edit_steps "1836: Emboss1" "$emboss_steps"
  edit_depth Emboss1 Emboss depth "2 mm"
  timing_lines "GitHub #1836's Emboss design"
  body_lines "GitHub #1836's Emboss design"
  ui_stop_app
}

ui_start_display
[ "$HAVE_1285" = 1 ] && reported_1285
[ "$HAVE_1836" = 1 ] && reported_1836
if [ "$goals_missed" -gt 0 ] && [ "${UI_DENSE_DXF_REPORTED_GOALS_FAIL:-0}" = 1 ]; then
  ui_fail "$goals_missed goal(s) not met: an edit over the model's time plus 1 s, Extrude2's edit over 1.5 s in all, or the drawing's sketch mode, the insert or the window's answer over its goal (Reported goal lines above)"
fi
ui_finish "the reporters' drawings and designs timed in the window (Reported times above)"
