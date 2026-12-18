#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/files app/OcctViewer.cpp core/sketch core/model-api/src/sketch.rs core/model-base/src/topo.rs
# check-all sources: app/view/SketchEntityBatch.cpp app/view/SketchDashLines.cpp app/view/ViewEdges.cpp app/MainWindow.cpp core/ffi/src/lib.rs
# A dense DXF drawing in the window, each stage timed (mitcad#4966, a
# follow-up of mitcad#4885): the generated drawing of
# tools/cli/dense-dxf-timing-test.py (R12, closed POLYLINEs of lines and
# bulge arcs: a wavy frame round 202 wavy rings, 22571 vertices) opened
# with --open, as File > Import inserts a drawing into a new sketch, with
# MITCAD_LOG_TIMING=1:
#   - the insert logged with exactly its 22571 curves, 27621 points (the
#     vertices and the 5050 arc centers) and 203 profiles, within
#     LIMIT_INSERT_MS of the window being shown;
#   - the window then answers at once (the sync key within LIMIT_SYNC_MS);
#   - the sketch edited from the timeline (a double-click): each reload of
#     the sketch within LIMIT_RELOAD_MS, and a refresh that kept every
#     entity computes at most LIMIT_THROUGH_AGAIN of their copies through
#     the bodies again;
#   - the drawing's entities and their copies through the bodies drawn by
#     at most LIMIT_BATCH_OBJECTS batch objects ("View sketch batches:",
#     mitcad#5257), each entity still its own pickable object: one view
#     object per entity and per copy before;
#   - the whole open within LIMIT_OPEN_MS, from the application's logged
#     start of the open ("Open of dense-drawing.dxf started at <ms> ms since
#     the epoch") to the drawing inserted ("Open of dense-drawing.dxf ended
#     at <ms> ms since the epoch"; --open inserts it before the window is
#     shown), the scene's sketch entities built within
#     LIMIT_SCENE_MS each time ("Timing display sketch entities"), sketch
#     mode shown and answering within LIMIT_EDIT_MS, each pointer move over
#     the drawing in sketch mode answered within LIMIT_SYNC_MS.
# Every wall-clock limit is times MITCAD_TEST_TIME_SCALE; the whole stages'
# limits are a margin over what the bundle checks' loaded machines
# measured; the tickets' goals for them (10 s, 3 s, 1 s, times the scale)
# are printed ("goal: ...") and fail the test only in a diagnosis run with
# UI_DENSE_DXF_GOALS_FAIL=1 (mitcad#5335). They stay advisory by default
# (mitcad#5392): bundle-dev-1022 measured the open's build of the scene's
# sketch entities at 1093 ms against its 1 s goal on a loaded machine, a
# timing target that load moves, not a step back.
# Every time is printed ("Times: ...") with the application's Timing lines
# of 100 ms or more (frames from 1 s) and every line of the parts of sketch
# mode's reloads and of the view's sketch entities ("Timing sketch reload
# read", "... load", "... changed", "Timing sketch entity records",
# "Timing display sketch entities: ..., kept N ms, made N ms, through the
# bodies N ms, ..."), and sketch mode's own Timing lines of 20 ms or more
# with its frames counted and summed (mitcad#5335) and its wait split into
# the clicks and the selection before the entry, the entry, and the frames
# and the view's turn after it, to the answer (from the application's
# "Sketch mode enter started/ended at <ms> ms since the epoch",
# mitcad#5392), before the limits are checked, so a failure says where the
# time goes.
#
# Runs headless on Xvfb (see ui-test-lib.sh). The drawing is written to
# UI_DENSE_DXF_WORK (build/ui-dense-dxf by default).
# Usage: tools/ui-dense-dxf-test.sh (UI_DENSE_DXF_GOALS_FAIL=1: the goals failed too)

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2

# Every wall-clock limit is times the check's time scale
# (MITCAD_TEST_TIME_SCALE, tools/test-time-scale.sh).
LIMIT_INSERT_MS=$((5000 * TIME_SCALE))
LIMIT_SYNC_MS=$((1000 * TIME_SCALE))
# Each reload of the sketch in sketch mode (some 0.3 s; 3 s before the fix).
LIMIT_RELOAD_MS=$((1000 * TIME_SCALE))
# The whole stages (mitcad#5257): a margin over the most the bundle checks'
# loaded machines measured (bundle-dev-995: the open 11.9 to 13.4 s, sketch
# mode 4.5 to 8.4 s, the scene's sketch entities 1.4 to 3.2 s), so that
# only a step back fails.
LIMIT_OPEN_MS=$((20000 * TIME_SCALE))
LIMIT_EDIT_MS=$((12000 * TIME_SCALE))
LIMIT_SCENE_MS=$((5000 * TIME_SCALE))
# The tickets' goals for the same stages (mitcad#5257, mitcad#5335), times
# the time scale: printed ("goal: ..."), failed only with
# UI_DENSE_DXF_GOALS_FAIL=1 (advisory by default, mitcad#5392).
GOAL_OPEN_MS=$((10000 * TIME_SCALE))
GOAL_EDIT_MS=$((3000 * TIME_SCALE))
GOAL_SCENE_MS=$((1000 * TIME_SCALE))
GOALS_FAIL=${UI_DENSE_DXF_GOALS_FAIL:-0}
# Copies through the bodies computed again by a refresh that kept every
# entity (none expected; all 50192 before the fix).
LIMIT_THROUGH_AGAIN=100
# The batch objects that draw the 50192 entities and their 27621 copies
# through the bodies (some 40: at most 2048 members each, per layer).
LIMIT_BATCH_OBJECTS=64
CURVES=22571
# The 22571 shared vertices and the centers of the 5050 arcs.
POINTS=27621
PROFILES=203

export MITCAD_LOG_TIMING=1
# As a user runs it: without the UI tests' logs of pick places and volumes,
# which would log every curve.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES
# The window may come only once the drawing is in.
export UI_WINDOW_WAIT=${UI_WINDOW_WAIT:-600}
WORK=${UI_DENSE_DXF_WORK:-$here/../build/ui-dense-dxf}
mkdir -p "$WORK"
DXF=$WORK/dense-drawing.dxf
python3 -I "$here/cli/dense-dxf-timing-test.py" --write-dxf "$DXF" ||
  { echo "FAIL: the drawing was not written"; exit 1; }
trap 'ui_cleanup' EXIT

FAILURES=()
now_ms() { echo $(($(date +%s%N) / 1000000)); }
# over "what" ms limit: a failure when ms is over the limit.
over() {
  [ "$2" -le "$3" ] || FAILURES+=("$1 took $2 ms, more than $3 ms")
}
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

ui_start_display
started=$(now_ms)
ui_start_app --open "$DXF"
shown=$(now_ms)
echo "ok   the window shown after $((shown - started)) ms"
wait_line "Inserted dense-drawing.dxf into " 0 600 ||
  ui_fail "the drawing was not inserted within 600 s"
inserted=$(now_ms)
INSERT_MS=$((inserted - shown))
SHOWN_MS=$((shown - started))
# The open from when the application starts opening the file (its log line
# "Open of <file> started at <ms> ms since the epoch", on the clock now_ms
# reads), not from the application's own start, which a loaded machine
# stretches before any of the drawing's work.
OPEN_START=$(sed -n 's/^Open of dense-drawing\.dxf started at \([0-9]*\) ms since the epoch$/\1/p' "$UI_LOG" | head -1)
[ -n "$OPEN_START" ] || ui_fail "the open's start was not logged (Open of dense-drawing.dxf started at …)"
# To when the application logged the drawing inserted ("Open of <file> ended
# at <ms> ms since the epoch", right after its "Inserted" line; mitcad#5257),
# not to when this script saw that line: ui_start_app's sync and idle wait
# came first, after the window's first frame (2.2 s on the software
# renderer of a loaded node), which is not the open's.
OPEN_END=$(sed -n 's/^Open of dense-drawing\.dxf ended at \([0-9]*\) ms since the epoch$/\1/p' "$UI_LOG" | head -1)
[ -n "$OPEN_END" ] || ui_fail "the open's end was not logged (Open of dense-drawing.dxf ended at …)"
OPEN_MS=$((OPEN_END - OPEN_START))
LINE=$(grep -m 1 "^Inserted dense-drawing.dxf into " "$UI_LOG")
echo "ok   $LINE"
case $LINE in
*": $CURVES curves, $POINTS points, 0 texts, $PROFILES profiles"*) ;;
*) ui_fail "the drawing's $CURVES curves, $POINTS points and $PROFILES profiles: $LINE" ;;
esac
SKETCH=$(sed -n "s/^Inserted dense-drawing.dxf into \([^:]*\): .*/\1/p" <<< "$LINE")

t=$(now_ms)
ui_sync
SYNC_MS=$(($(now_ms) - t))
ui_wait_idle

# The sketch edited from the timeline; once more when the double-click was
# taken as two clicks (ui_double_click_expect's reason). The log's lines
# from here to sketch mode answering are sketch mode's (mitcad#5335).
EDIT_FROM=$(wc -l < "$UI_LOG")
t=$(now_ms)
editing=$(grep -c "^Editing sketch " "$UI_LOG")
ui_double_click_logged "Timeline $SKETCH"
if ! wait_line "Editing sketch " "$editing" 20; then
  ui_wait_idle
  t=$(now_ms)
  ui_double_click_logged "Timeline $SKETCH"
  wait_line "Editing sketch " "$editing" 300 || ui_fail "the sketch was not edited"
fi
ui_sync
ANSWERED=$(now_ms)
EDIT_MS=$((ANSWERED - t))
EDIT_CLICKED=$t
EDIT_TO=$(wc -l < "$UI_LOG")
ui_crashed && ui_fail "crashed in sketch mode"
echo "ok   $(grep "^Editing sketch " "$UI_LOG" | tail -1)"

# The pointer over the drawing in sketch mode: each move answered.
MOVES=()
for at in "30 30" "50 50" "70 60" "40 70"; do
  t=$(now_ms)
  xdotool mousemove $(ui_view_at $at)
  ui_sync
  MOVES+=("$(($(now_ms) - t))")
done
ui_crashed && ui_fail "crashed while the pointer moved in sketch mode"

SCENE=$(sed -n 's/^Timing display sketch entities: \([0-9]*\)\(\.[0-9]*\)\{0,1\} ms.*/\1/p' "$UI_LOG")
# The view objects that draw the drawing (mitcad#5257): the most entities
# and copies the batches drew, and how many objects drew them then.
BATCHES=$(sed -n 's/^View sketch batches: \([0-9]*\) batch objects draw \([0-9]*\) entities and copies$/\2 \1/p' \
  "$UI_LOG" | sort -n | tail -1)
BATCH_MEMBERS=${BATCHES% *}
BATCH_OBJECTS=${BATCHES#* }
echo "View sketch batches: ${BATCH_OBJECTS:-no} batch objects drew ${BATCH_MEMBERS:-no} entities and copies at most"
echo "Times: the window shown $SHOWN_MS ms after the start, the open with the insert $OPEN_MS ms from its start" \
  "(limit $LIMIT_OPEN_MS), insert $INSERT_MS ms after the window (limit $LIMIT_INSERT_MS)," \
  "sync after it $SYNC_MS ms (limit $LIMIT_SYNC_MS), sketch mode $EDIT_MS ms (limit $LIMIT_EDIT_MS)," \
  "pointer moves ${MOVES[*]} ms (limit $LIMIT_SYNC_MS each)," \
  "scene's sketch entities $(echo $SCENE) ms (limit $LIMIT_SCENE_MS each)"
# Frames (some 150 ms each on the hidden display's software renderer) only
# from 1 s, so that they do not crowd out the rest.
echo "Timing lines of 100 ms or more (frames of 1 s or more):"
grep -E '^Timing .*: [0-9]+(\.[0-9]+)? ms' "$UI_LOG" |
  awk '{ least = ($0 ~ /^Timing (frame|frame swap|pointer to frame|view paint layer[a-z ]*):/) ? 1000 : 100
         for (i = 1; i <= NF; i++) if ($(i) == "ms" || $(i) == "ms,") { v = $(i - 1); gsub(/[^0-9.]/, "", v); if (v + 0 >= least) { print "  " $0; break } } }' |
  head -150
# The parts of sketch mode's reload and of the view's sketch entities, each
# line whatever its time: where the stages over their limits go.
echo "Parts of the sketch reloads and of the sketch entities:"
grep -E '^Timing (sketch reload[a-z ]*|sketch item list|sketch palette refresh|sketch entity records|sketch dimensions shown|display sketch entities):' "$UI_LOG" |
  head -120 | sed 's/^/  /'
grep -E '^Selection timing: ' "$UI_LOG" | head -10 | sed 's/^/  /'
grep -E 'Computing .* (done in|cancelled after)' "$UI_LOG" | head -20 | sed 's/^/  /'
# Sketch mode's own lines (mitcad#5335): from the double-click to its
# answer, every Timing line of 20 ms or more but the frames, and the frames
# drawn meanwhile, counted and summed, so that the stage's whole time is
# accounted for.
echo "Sketch mode's Timing lines of 20 ms or more (log lines $((EDIT_FROM + 1)) to $EDIT_TO):"
sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" |
  grep -E '^(Timing |Selection timing: )' |
  grep -vE '^Timing (frame|frame swap|pointer to frame|view paint layer[a-z ]*):' |
  awk '/^Selection timing: / { print "  " $0; next }
       { for (i = 1; i <= NF; i++) if ($(i) == "ms" || $(i) == "ms,") { v = $(i - 1); gsub(/[^0-9.]/, "", v); if (v + 0 >= 20) { print "  " $0 }; break } }' |
  head -120
sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" |
  sed -n 's/^Timing \(frame\|frame swap\): \([0-9.]*\) ms.*/\1|\2/p' |
  awk -F'|' '{ n[$1]++; s[$1] += $2; if ($2 + 0 > m[$1] + 0) m[$1] = $2 }
       END { for (k in n) printf "  sketch mode %ss: %d, %.0f ms in all, the longest %.0f ms\n", k, n[k], s[k], m[k] }'
# Sketch mode's wait in three (mitcad#5392): from the double-click to the
# entry's start (the clicks, the timeline's hover and the selection), the
# entry itself ("Timing sketch mode enter"), and from its end to the
# answer (the frames, the view's turn to the sketch). A "frame swap" line
# is the time between two frames shown, the entry's time included.
ENTER_START=$(sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" |
  sed -n 's/^Sketch mode enter started at \([0-9]*\) ms since the epoch$/\1/p' | tail -1)
ENTER_END=$(sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" |
  sed -n 's/^Sketch mode enter ended at \([0-9]*\) ms since the epoch$/\1/p' | tail -1)
if [ -n "$ENTER_START" ] && [ -n "$ENTER_END" ]; then
  echo "  sketch mode's wait: $((ENTER_START - EDIT_CLICKED)) ms before the entry (the clicks, the hover, the selection)," \
    "$((ENTER_END - ENTER_START)) ms the entry, $((ANSWERED - ENTER_END)) ms after it to the answer (frames, the view's turn)"
else
  echo "  sketch mode's wait: the entry's start and end not logged (Sketch mode enter started/ended at ...)"
fi

# The stages fixed (mitcad#4966), checked:
over "the insert" "$INSERT_MS" "$LIMIT_INSERT_MS"
over "the window's answer after the insert" "$SYNC_MS" "$LIMIT_SYNC_MS"
# Each reload of the sketch in sketch mode (3.1 s and 3.4 s while the list
# of steps looked the origin point up once per point).
for ms in $(sed -n 's/^Timing sketch reload: \([0-9]*\)\(\.[0-9]*\)\{0,1\} ms.*/\1/p' "$UI_LOG"); do
  over "a reload of the sketch in sketch mode" "$ms" "$LIMIT_RELOAD_MS"
done
[ -n "$(grep -m 1 '^Timing sketch reload: ' "$UI_LOG")" ] ||
  FAILURES+=("no reload of the sketch timed in sketch mode")
# A refresh that kept every entity gives their copies through the bodies
# the style they had: none computed again (every one, 50192, before).
KEPT_ALL=$(grep -E '^Timing display sketch entities: [0-9.]+ ms, [1-9][0-9]* entities, 0 new;' "$UI_LOG")
[ -n "$KEPT_ALL" ] || FAILURES+=("no refresh that kept the sketch's entities")
while read -r again; do
  [ -z "$again" ] && continue
  [ "$again" -le "$LIMIT_THROUGH_AGAIN" ] ||
    FAILURES+=("a refresh that kept every entity computed $again of their copies through the bodies again, more than $LIMIT_THROUGH_AGAIN")
done < <(sed -n 's/.*through the bodies [0-9.]* ms (\([0-9]*\) computed again).*/\1/p' <<< "$KEPT_ALL")
# The entities and copies drawn by a few batch objects (mitcad#5257), not
# one object each: all 50192 entities at least, in at most
# LIMIT_BATCH_OBJECTS objects.
if [ -z "$BATCHES" ]; then
  FAILURES+=("no line says which batch objects draw the sketch entities")
elif [ "$BATCH_MEMBERS" -lt $((CURVES + POINTS)) ] || [ "$BATCH_OBJECTS" -gt "$LIMIT_BATCH_OBJECTS" ]; then
  FAILURES+=("$BATCH_OBJECTS batch objects drew $BATCH_MEMBERS entities and copies: expected all $((CURVES + POINTS)) entities in at most $LIMIT_BATCH_OBJECTS")
fi
# The whole stages a person waits for (mitcad#5257): failed over their
# limits (a step back); over their goals below only in a diagnosis run
# (mitcad#5335).
over "the open (from the open's start to the drawing inserted)" "$OPEN_MS" "$LIMIT_OPEN_MS"
over "sketch mode" "$EDIT_MS" "$LIMIT_EDIT_MS"
for ms in "${MOVES[@]}"; do
  over "a pointer move in sketch mode" "$ms" "$LIMIT_SYNC_MS"
done
for ms in $SCENE; do
  over "the scene's sketch entities" "$ms" "$LIMIT_SCENE_MS"
done
# The goals (mitcad#5335): failed too with UI_DENSE_DXF_GOALS_FAIL=1.
goal() {
  if [ "$2" -le "$3" ]; then
    echo "goal: $1 $2 ms, within $3 ms"
  else
    echo "goal: $1 $2 ms, not yet within $3 ms (time scale $TIME_SCALE)"
    if [ "$GOALS_FAIL" = 1 ]; then
      FAILURES+=("the goal for $1: $2 ms, more than $3 ms")
    fi
  fi
}
goal "the open" "$OPEN_MS" "$GOAL_OPEN_MS"
goal "sketch mode" "$EDIT_MS" "$GOAL_EDIT_MS"
for ms in $SCENE; do
  goal "the scene's sketch entities" "$ms" "$GOAL_SCENE_MS"
done
if [ "${#FAILURES[@]}" -gt 0 ]; then
  printf 'over: %s\n' "${FAILURES[@]}"
  ui_fail "${#FAILURES[@]} stages over their limits (Times above)"
fi
ui_finish "a dense drawing of $CURVES curves inserted and edited, every stage within its limit"
