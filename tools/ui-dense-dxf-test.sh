#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/files app/OcctViewer.cpp core/sketch core/model-api/src/sketch.rs core/model-base/src/topo.rs
# check-all sources: app/view/SketchEntityBatch.cpp app/view/SketchDashLines.cpp app/view/ViewEdges.cpp app/MainWindow.cpp core/ffi/src/lib.rs app/browser/FeaturePresentation.hpp
# check-all sources: app/view/SketchEntityBatch.cpp app/view/SketchDashLines.cpp app/view/ViewEdges.cpp app/MainWindow.cpp core/ffi/src/lib.rs
# check-all sources: app/browser/FeaturePresentation.hpp core/model-api/src/sketch_plane_def.rs
# check-all sources: app/MainWindowSketchEntry.cpp app/framework/DocumentSession.cpp app/framework/SharedLoop.hpp app/view/ViewPaintLayer.cpp
# check-all alone: its stages are timed against limits and goals
# A dense DXF drawing in the window, each stage timed (mitcad#4966, a
# follow-up of mitcad#4885): the generated drawing of
# tools/cli/dense-dxf-timing-test.py (R12, closed POLYLINEs of lines and
# bulge arcs: a wavy frame round 202 wavy rings, 22571 vertices) inserted
# into a new sketch of an empty design with File > Import (its path typed
# into the Import dialog, the Insert DXF dialog's defaults: XY, mm; --open
# opens a DXF file as a drawing since mitcad#4736, mitcad#5618), with
# MITCAD_LOG_TIMING=1:
#   - the insert logged with exactly its 22571 curves, 27621 points (the
#     vertices and the 5050 arc centers) and 203 profiles;
#   - the window then answers at once (the sync key within LIMIT_SYNC_MS);
#   - the sketch edited from the timeline (a double-click): each reload of
#     the sketch within LIMIT_RELOAD_MS, and a refresh that kept every
#     entity computes at most LIMIT_THROUGH_AGAIN of their copies through
#     the bodies again;
#   - the drawing's entities and their copies through the bodies drawn by
#     at most LIMIT_BATCH_OBJECTS batch objects ("View sketch batches:",
#     mitcad#5257), each entity still its own pickable object: one view
#     object per entity and per copy before;
#   - the whole insert within LIMIT_OPEN_MS, from the application's logged
#     start of its work once the Insert DXF dialog is answered ("Insert of
#     dense-drawing.dxf started at <ms> ms since the epoch") to the drawing
#     inserted and the scene refreshed ("Insert of dense-drawing.dxf ended
#     at <ms> ms since the epoch"), the scene's sketch entities built within
#     LIMIT_SCENE_MS each time ("Timing display sketch entities"), sketch
#     mode shown and answering within LIMIT_EDIT_MS (from the double-click
#     on the sketch's timeline row, the pointer resting on the row and its
#     hover answered first, mitcad#5833), each pointer move over
#     the drawing in sketch mode answered within LIMIT_SYNC_MS;
#   - the entities and copies drawn alike sharing their styles (at most
#     LIMIT_STYLES made, mitcad#6489);
#   - every edge of the 203 regions' outlines (42771) left to the sketch
#     curve on it ("View profile outlines:", mitcad#5779), found for all of
#     them on all cores with the scene's sketch entities (mitcad#5495);
#   - an entity of the drawing found under the pointer in sketch mode
#     ("Sketch overlay hover:"): the entities are displayed without a
#     presentation of their own, and picked all the same (mitcad#5495);
#   - from the row's hover to sketch mode's answer, the sketch's whole
#     definition not read once ("Timing sketch definition read", the
#     feature query of a sketch, mitcad#5910): the selection card, the
#     row's tooltip and the double-click read the sketch's type and plane
#     alone (each such read wrote out the 50192 entities, 0.13 to 0.18 s);
#   - the drawing's step in sketch mode's steps list counting its 50192
#     items, and its hover list listing a row for each (mitcad#5495: the
#     rows of so large a step are made only when the list shows them).
# Every wall-clock limit is times MITCAD_TEST_TIME_SCALE; the whole stages'
# limits are a margin over what the bundle checks' loaded machines
# measured; the tickets' goals for them (10 s, 3 s, 1 s, times the scale)
# are printed ("goal: ...") and fail the test (mitcad#5495;
# UI_DENSE_DXF_GOALS_FAIL=0 prints them only). A goal is met by the stage's
# time less the time the application's UI thread waited for a processor
# meanwhile, ready to run while a loaded machine ran other work: the
# second field of its /proc schedstat, which the test reads before and
# after sketch mode and the application logs at the insert's start and end
# ("Insert of <file> started: the UI thread had waited <ms> ms for a
# processor") and with the scene's sketch entities ("...; waited for a
# processor <ms> ms"). The full times are printed beside them. A loaded
# check node (check-b, 17.12.2026: sketch mode 18478 ms, its refresh of
# the actions 25 times as long as on a quiet one) no longer fails a goal
# that the work itself meets; a step back in the work still does. Where
# the system does not tell the wait, nothing is taken off.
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
# UI_DENSE_DXF_WORK, which is left, or else to a temporary folder.
# Usage: tools/ui-dense-dxf-test.sh (UI_DENSE_DXF_GOALS_FAIL=0: the goals
# printed only, not failed)

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2

# Every wall-clock limit is times the check's time scale
# (MITCAD_TEST_TIME_SCALE, tools/test-time-scale.sh).
LIMIT_SYNC_MS=$((1000 * TIME_SCALE))
# Each reload of the sketch in sketch mode (some 0.3 s; 3 s before the fix).
LIMIT_RELOAD_MS=$((1000 * TIME_SCALE))
# The whole stages (mitcad#5257): a margin over the most the bundle checks'
# loaded machines measured (bundle-dev-995: the open 11.9 to 13.4 s, sketch
# mode 4.5 to 8.4 s, the scene's sketch entities 1.4 to 3.2 s), so that
# only a step back fails. The insert's limit and goal are the open's: the
# same reading and inserting, without the new document's set-up and with
# the scene's refresh (mitcad#5618).
LIMIT_OPEN_MS=$((20000 * TIME_SCALE))
LIMIT_EDIT_MS=$((12000 * TIME_SCALE))
LIMIT_SCENE_MS=$((5000 * TIME_SCALE))
# The tickets' goals for the same stages (mitcad#5257, mitcad#5335), times
# the time scale: printed ("goal: ...") and failed (mitcad#5495), each
# stage's time less its UI thread's wait for a processor; printed only with
# UI_DENSE_DXF_GOALS_FAIL=0.
GOAL_OPEN_MS=$((10000 * TIME_SCALE))
GOAL_EDIT_MS=$((3000 * TIME_SCALE))
GOAL_SCENE_MS=$((1000 * TIME_SCALE))
GOALS_FAIL=${UI_DENSE_DXF_GOALS_FAIL:-1}
# Copies through the bodies computed again by a refresh that kept every
# entity (none expected; all 50192 before the fix).
LIMIT_THROUGH_AGAIN=100
# The batch objects that draw the 50192 entities and their 27621 copies
# through the bodies (some 40: at most 2048 members each, per layer).
LIMIT_BATCH_OBJECTS=64
# The styles made for them (some 1600: one per look for each 128 entities or
# copies, OcctViewer::setSketchEntities' kStyleBlock; 77813 before
# mitcad#6489).
LIMIT_STYLES=3000
CURVES=22571
# The 22571 shared vertices and the centers of the 5050 arcs.
POINTS=27621
PROFILES=203
# The regions' outline edges: each of the 22571 curves once in the frame's
# region (its own boundary and its 202 holes), and the 20200 of the rings
# once more in the rings' own regions.
OUTLINE_EDGES=42771

export MITCAD_LOG_TIMING=1
# As a user runs it: without the UI tests' logs of pick places and volumes,
# which would log every curve.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES
WORK=${UI_DENSE_DXF_WORK:-}
if [ -n "$WORK" ]; then
  mkdir -p "$WORK"
  trap 'ui_cleanup' EXIT
else
  root=$(cd "$here/.." && pwd)
  mkdir -p "$root/build"
  WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-dense-dxf.XXXXXX") || exit 2
  trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
fi
DXF=$WORK/dense-drawing.dxf
python3 -I "$here/cli/dense-dxf-timing-test.py" --write-dxf "$DXF" ||
  { echo "FAIL: the drawing was not written"; exit 1; }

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
# ui_thread_waited_ms: how long the application's UI thread (its main
# thread) has waited for a processor since it started, whole ms: the second
# field of its /proc schedstat (mitcad#5495); empty where the system does
# not tell it.
ui_thread_waited_ms() {
  local pid
  pid=$(ui_app_pid)
  awk '{ printf "%d\n", $2 / 1000000 }' "/proc/$pid/task/$pid/schedstat" 2> /dev/null
}
# waited_between before after: what the thread waited between two readings;
# 0 when either is unknown.
waited_between() {
  if [ -n "$1" ] && [ -n "$2" ] && [ "$2" -ge "$1" ]; then
    echo $(($2 - $1))
  else
    echo 0
  fi
}

ui_start_display
started=$(now_ms)
ui_start_app --no-native-dialogs
shown=$(now_ms)
echo "ok   the window shown after $((shown - started)) ms"
SHOWN_MS=$((shown - started))
ui_wait_idle
# File > Import, the drawing's path typed into the Import dialog; the
# Insert DXF dialog, once it has read the drawing's unit and layers,
# answered with its defaults (a new sketch on XY, in mm).
dialogs=$(grep -c "^Insert DXF OK at " "$UI_LOG")
ui_key alt+f
ui_sync
ui_key i
ui_type_path 'Import' "$DXF"
wait_line "Insert DXF OK at " "$dialogs" 120 || ui_fail "the Insert DXF dialog did not open within 120 s"
ui_focus_dialog "$(ui_title_regex 'Insert DXF')"
ui_key Return
wait_line "Inserted dense-drawing.dxf into " 0 600 ||
  ui_fail "the drawing was not inserted within 600 s"
ui_focus_main
# The insert from when the application starts its work, the dialog
# answered (its log line "Insert of <file> started at <ms> ms since the
# epoch", on the clock now_ms reads), to when it logged the drawing
# inserted and the scene refreshed ("Insert of <file> ended at <ms> ms
# since the epoch", right after its "Inserted" line; mitcad#5618, as the
# open's lines before, mitcad#5257), not to when this script saw that
# line.
OPEN_START=$(sed -n 's/^Insert of dense-drawing\.dxf started at \([0-9]*\) ms since the epoch$/\1/p' "$UI_LOG" | head -1)
[ -n "$OPEN_START" ] || ui_fail "the insert's start was not logged (Insert of dense-drawing.dxf started at …)"
wait_line "Insert of dense-drawing.dxf ended at " 0 60 ||
  ui_fail "the insert's end was not logged (Insert of dense-drawing.dxf ended at …)"
OPEN_END=$(sed -n 's/^Insert of dense-drawing\.dxf ended at \([0-9]*\) ms since the epoch$/\1/p' "$UI_LOG" | head -1)
OPEN_MS=$((OPEN_END - OPEN_START))
# What the UI thread waited for a processor between them (mitcad#5495).
OPEN_WAITED=$(waited_between \
  "$(sed -n 's/^Insert of dense-drawing\.dxf started: the UI thread had waited \([0-9]*\) ms for a processor$/\1/p' "$UI_LOG" | head -1)" \
  "$(sed -n 's/^Insert of dense-drawing\.dxf ended: the UI thread had waited \([0-9]*\) ms for a processor$/\1/p' "$UI_LOG" | head -1)")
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
# Sketch mode is timed from the double-click (mitcad#5833): the row's
# place is found in the log and the pointer is put on it first, its hover
# answered, as a person's pointer rests on the row before they click; this
# script's search of the log and the row's hover were counted before.
# The hover's own time is printed (Times: "the row's hover").
row_at=$(ui_logged_at "Timeline $SKETCH") || ui_failed_within "$row_at"
# The log's lines from the row's hover on: the sketch's whole definition is
# not read in them (mitcad#5910).
HOVER_FROM=$(wc -l < "$UI_LOG")
t=$(now_ms)
xdotool mousemove $row_at
ui_sync
HOVER_MS=$(($(now_ms) - t))
EDIT_FROM=$(wc -l < "$UI_LOG")
t=$(now_ms)
# The UI thread's wait for a processor from here to the answer
# (mitcad#5495).
edit_waited_from=$(ui_thread_waited_ms)
editing=$(grep -c "^Editing sketch " "$UI_LOG")
xdotool click --repeat 2 --delay 80 1
if ! wait_line "Editing sketch " "$editing" 20; then
  ui_wait_idle
  t=$(now_ms)
  edit_waited_from=$(ui_thread_waited_ms)
  ui_double_click_logged "Timeline $SKETCH"
  wait_line "Editing sketch " "$editing" 300 || ui_fail "the sketch was not edited"
fi
ui_sync
ANSWERED=$(now_ms)
EDIT_WAITED=$(waited_between "$edit_waited_from" "$(ui_thread_waited_ms)")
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
# Each of them with what the UI thread waited for a processor meanwhile
# ("...; waited for a processor <ms> ms", mitcad#5495; 0 where not told).
mapfile -t SCENE_LIST <<< "$SCENE"
mapfile -t SCENE_WAITED < <(awk '/^Timing display sketch entities: / {
    w = 0
    if (match($0, /waited for a processor [0-9.]+ ms/)) w = int(substr($0, RSTART + 23, RLENGTH - 26))
    print w }' "$UI_LOG")
# The view objects that draw the drawing (mitcad#5257): the most entities
# and copies the batches drew, and how many objects drew them then.
BATCHES=$(sed -n 's/^View sketch batches: \([0-9]*\) batch objects draw \([0-9]*\) entities and copies$/\2 \1/p' \
  "$UI_LOG" | sort -n | tail -1)
BATCH_MEMBERS=${BATCHES% *}
BATCH_OBJECTS=${BATCHES#* }

# The drawing's one step in the sketch's steps list (mitcad#5495): its cell
# counts all its items, made without their rows' words; its hover list,
# under the pointer, lists a row for each. After the times above, which
# the hover does not change.
ITEMS=$((CURVES + POINTS))
STEP_LINE=$(grep '^Sketch steps: ' "$UI_LOG" | tail -1)
STEP=$(sed -n 's/^Sketch steps: \(s[0-9]*\) import_dxf x[0-9]*$/\1/p' <<< "$STEP_LINE")
case $STEP_LINE in
*" import_dxf x$ITEMS") echo "ok   $STEP_LINE" ;;
*) FAILURES+=("the drawing's step does not count its $ITEMS items: ${STEP_LINE:-no steps logged}") ;;
esac
if [ -n "$STEP" ]; then
  hovered=$(grep -c "^Sketch step $STEP hover list: " "$UI_LOG")
  step_at=$(ui_logged_at "Sketch step $STEP") || ui_failed_within "$step_at"
  xdotool mousemove $step_at
  if wait_line "Sketch step $STEP hover list: " "$hovered" 120; then
    ROWS=$(grep "^Sketch step $STEP hover list: " "$UI_LOG" | tail -1 | awk -F', ' '{ print NF }')
    if [ "$ROWS" = "$ITEMS" ]; then
      echo "ok   the step's hover list lists its $ITEMS items"
    else
      FAILURES+=("the step's hover list lists ${ROWS:-no} rows, not its $ITEMS items")
    fi
  else
    FAILURES+=("no hover list for the drawing's step $STEP")
  fi
  xdotool mousemove $(ui_view_at 50 50)
  ui_sync
  ui_crashed && ui_fail "crashed while the step's hover list showed"
fi
echo "View sketch batches: ${BATCH_OBJECTS:-no} batch objects drew ${BATCH_MEMBERS:-no} entities and copies at most"
echo "Times: the window shown $SHOWN_MS ms after the start, the insert $OPEN_MS ms from its start" \
  "(limit $LIMIT_OPEN_MS)," \
  "sync after it $SYNC_MS ms (limit $LIMIT_SYNC_MS), the row's hover $HOVER_MS ms (no limit)," \
  "sketch mode $EDIT_MS ms from the double-click (limit $LIMIT_EDIT_MS)," \
  "pointer moves ${MOVES[*]} ms (limit $LIMIT_SYNC_MS each)," \
  "scene's sketch entities $(echo $SCENE) ms (limit $LIMIT_SCENE_MS each)"
echo "Waits of the UI thread for a processor (mitcad#5495): the insert $OPEN_WAITED ms, sketch mode $EDIT_WAITED ms," \
  "scene's sketch entities ${SCENE_WAITED[*]:-none} ms"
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
grep -E '^Timing (sketch reload[a-z ]*|sketch item list|sketch palette refresh|sketch entity records|sketch dimensions shown|display sketch entities|profile outlines|sketch batches|refresh actions[a-z ]*):' "$UI_LOG" |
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
# entry's start (the clicks, the timeline's hover, the selection and the
# sketch read and loaded on the worker, mitcad#6364), the
# entry itself ("Timing sketch mode enter"), and from its end to the
# answer (the frames, the view's turn to the sketch). A "frame swap" line
# is the time between two frames shown, the entry's time included.
ENTER_START=$(sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" |
  sed -n 's/^Sketch mode enter started at \([0-9]*\) ms since the epoch$/\1/p' | tail -1)
ENTER_END=$(sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" |
  sed -n 's/^Sketch mode enter ended at \([0-9]*\) ms since the epoch$/\1/p' | tail -1)
if [ -n "$ENTER_START" ] && [ -n "$ENTER_END" ]; then
  echo "goal: sketch mode, in parts: $((ENTER_START - EDIT_CLICKED)) ms before the entry (the clicks, the hover, the selection, the sketch read and loaded)," \
    "$((ENTER_END - ENTER_START)) ms the entry, $((ANSWERED - ENTER_END)) ms after it to the answer (frames, the view's turn)"
  # The part before the entry in its steps (mitcad#6489): the selection, the
  # frames drawn apart from the sketch's reading, that reading with its part
  # on the worker, and the frames drawn during it or before the entry began
  # (none asked for by a job that only reads).
  sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" | awk '
    /^Sketch mode enter started at / { exit }
    /^Selection timing: view / { selection += $4 }
    /^Wait cursor on: open sketch/ || /^Computing open sketch started/ { reading = 1 }
    /^Timing frame: / { if (reading) { inside++; insideMs += $3 } else { frames++; framesMs += $3 } }
    /^Timing worker: .* ms, open sketch / { worker += $3 }
    /^Timing sketch mode prepare: / { prepare += $5; reading = 1 }
    END { printf "goal: sketch mode, before the entry: the selection %.0f ms, %d frame(s) %.0f ms, the sketch %.0f ms (the worker %.0f ms), %d frame(s) %.0f ms from its reading to the entry\n", selection, frames, framesMs, prepare, worker, inside, insideMs }'
  # What the window's thread did in the redraws of sketch mode's frames
  # (mitcad#6489): the time it ran, the time it waited for a processor, and
  # the rest, blocked: the software renderer's threads drawing. The goal
  # takes off the second only.
  sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" | awk '
    /^Timing frame: / && match($0, /redraw [0-9.]+ ms \(this thread ran [0-9.]+ ms, waited for a processor [0-9.]+ ms\)/) {
      split(substr($0, RSTART, RLENGTH), word, " ")
      n++; redraw += word[2]; ran += word[7]; waited += word[13]
    }
    END { if (n) printf "goal: sketch mode, its %d frames: redrawn in %.0f ms, of it the window'"'"'s thread ran %.0f ms, waited for a processor %.0f ms, was blocked %.0f ms\n", n, redraw, ran, waited, redraw - ran - waited }'
else
  echo "  sketch mode's wait: the entry's start and end not logged (Sketch mode enter started/ended at ...)"
fi
# The sketch's whole definition read from the row's hover to sketch mode's
# answer (mitcad#5910: the selection card's summary and plane line, the
# row's tooltip and the double-click's type read it, 0.13 to 0.18 s each):
# each read printed, none expected.
DEFINITION_READS=$(sed -n "$((HOVER_FROM + 1)),${EDIT_TO}p" "$UI_LOG" | grep -E '^Timing sketch definition read: ')
if [ -n "$DEFINITION_READS" ]; then
  echo "The sketch's whole definition read from the row's hover to sketch mode's answer:"
  sed 's/^/  /' <<< "$DEFINITION_READS"
  FAILURES+=("the sketch's whole definition was read $(wc -l <<< "$DEFINITION_READS") time(s) from the row's hover to sketch mode's answer, none expected")
else
  echo "ok   the sketch's whole definition not read from the row's hover to sketch mode's answer"
fi

# Each region's outline left to the curves on it (mitcad#5779), as the view
# drew them last before sketch mode: the curves' boxes and the edges on them
# are found on all cores (mitcad#5495), with the same answer.
OUTLINES=$(head -n "$HOVER_FROM" "$UI_LOG" | grep '^View profile outlines: ' | tail -1)
case $OUTLINES in
"View profile outlines: $PROFILES regions, $OUTLINE_EDGES of $OUTLINE_EDGES edges drawn by their curves")
  echo "ok   $OUTLINES"
  ;;
*) FAILURES+=("not every edge of the regions' outlines is left to its curve: ${OUTLINES:-no outlines logged}") ;;
esac
# An entity found under the pointer over the drawing in sketch mode: its
# picks work without a presentation of its own (mitcad#5495).
HOVERED=$(grep -m 1 -E '^Sketch overlay hover: [pc][0-9]+ in ' "$UI_LOG")
if [ -n "$HOVERED" ]; then
  echo "ok   $HOVERED"
else
  FAILURES+=("no entity of the drawing found under the pointer in sketch mode")
fi

# The stages fixed (mitcad#4966), checked:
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
# Sketch mode's refresh finds the list as it is shown (mitcad#6489): no
# entity taken out of its map and put into another.
grep -q '; the list as shown' <<< "$KEPT_ALL" ||
  FAILURES+=("no refresh found the sketch's entities as they are shown")
# Whether sketch mode read the sketch again, or took what the last refresh
# read (none after a background evaluation, which may change the model).
PREPARED=$(sed -n "$((EDIT_FROM + 1)),${EDIT_TO}p" "$UI_LOG" | grep -m 1 '^Timing sketch mode prepare: ')
echo "goal: sketch mode, the sketch: ${PREPARED#Timing sketch mode prepare: }"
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
# The build that made every entity: its entities and copies drawn alike
# share their styles (mitcad#6489; one of its own for each of the 77813
# before, some 12 objects a style).
BUILT=$(grep -m 1 -E "^Timing display sketch entities: [0-9.]+ ms, $((CURVES + POINTS)) entities, $((CURVES + POINTS)) new;" "$UI_LOG")
STYLES=$(sed -n 's/.*; \([0-9]*\) styles made.*/\1/p' <<< "$BUILT")
if [ -z "$STYLES" ]; then
  FAILURES+=("no build of the drawing's $((CURVES + POINTS)) entities says how many styles it made")
elif [ "$STYLES" -gt "$LIMIT_STYLES" ]; then
  FAILURES+=("$STYLES styles made for the drawing's entities and copies, more than $LIMIT_STYLES")
else
  echo "ok   $STYLES styles made for the drawing's entities and their copies"
fi
# The whole stages a person waits for (mitcad#5257): failed over their
# limits (a step back), and over their goals below too (mitcad#5495).
over "the insert (from its start to the drawing inserted)" "$OPEN_MS" "$LIMIT_OPEN_MS"
over "sketch mode" "$EDIT_MS" "$LIMIT_EDIT_MS"
for ms in "${MOVES[@]}"; do
  over "a pointer move in sketch mode" "$ms" "$LIMIT_SYNC_MS"
done
for ms in $SCENE; do
  over "the scene's sketch entities" "$ms" "$LIMIT_SCENE_MS"
done
# The goals (mitcad#5335), failed unless UI_DENSE_DXF_GOALS_FAIL=0
# (mitcad#5495). goal "what" ms waited goal: the stage's time less what the
# UI thread waited for a processor meanwhile, against the goal.
goal() {
  local waited=${3:-0} net how
  net=$(($2 - waited))
  [ "$net" -ge 0 ] || net=0
  how="$2 ms,"
  if [ "$waited" -gt 0 ]; then
    how="$2 ms, $net ms without the $waited ms the UI thread waited for a processor,"
  fi
  if [ "$net" -le "$4" ]; then
    echo "goal: $1 $how within $4 ms"
  else
    echo "goal: $1 $how not within $4 ms (time scale $TIME_SCALE)"
    if [ "$GOALS_FAIL" = 1 ]; then
      FAILURES+=("the goal for $1: $net ms, more than $4 ms")
    fi
  fi
}
goal "the insert" "$OPEN_MS" "$OPEN_WAITED" "$GOAL_OPEN_MS"
goal "sketch mode" "$EDIT_MS" "$EDIT_WAITED" "$GOAL_EDIT_MS"
for i in "${!SCENE_LIST[@]}"; do
  [ -n "${SCENE_LIST[$i]}" ] || continue
  goal "the scene's sketch entities" "${SCENE_LIST[$i]}" "${SCENE_WAITED[$i]:-0}" "$GOAL_SCENE_MS"
done
# Where the drawing's build went, beside the goals in the check's own log
# (mitcad#6489), so that a miss names its largest part.
if [ -n "$BUILT" ]; then
  echo "goal: the scene's sketch entities, in parts: ${BUILT#Timing display sketch entities: }"
fi
if [ "${#FAILURES[@]}" -gt 0 ]; then
  printf 'over: %s\n' "${FAILURES[@]}"
  # The one line of a failed run that the check's own log always has (its
  # first 300 characters) names the stages with their times (mitcad#6489: a
  # first run on a loaded machine left only their number).
  OVER=$(printf '; %s' "${FAILURES[@]}")
  ui_fail "${#FAILURES[@]} stages over their limits: ${OVER#; }"
fi
ui_finish "a dense drawing of $CURVES curves inserted and edited, every stage within its limit"
