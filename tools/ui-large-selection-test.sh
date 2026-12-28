#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/browser
# check-all sources: app/framework/Selection.cpp app/framework/Selection.hpp tools/cli
# check-all sources: tools/ui-large-selection-lib.sh
# A whole large design selected and cleared (mitcad#1631, GitHub #235),
# through the real UI, on a design mitcad-cli makes: a 10 mm cube and a
# rectangular pattern of it, 16 x 16 (256 bodies, 3072 edges):
#   - A window over the whole view selects every edge; Esc clears it. The
#     view draws the edges of each body as one object, not one object each,
#     and a selected body from the view's own presentation of it, so both
#     finish at once. The timings are printed (the selection's parts, the
#     window's pick, the highlights' slices), none asserted.
#   - Then (mitcad#5721, GitHub #1799) a partial window over each quarter of
#     the view, the left ones from left to right, the right ones from right
#     to left (so they also take what they cross), each cleared
#     with Esc: the app answers within a time limit after each, and its
#     memory does not grow from the first
#     to the last: what a cleared selection's highlights took is given back
#     to the system (mitcad#6488), logged at the latest after the first Esc.
#     A window, another one at once while the first one's
#     highlights are drawn, and Esc: nothing stays selected, also after the
#     view is navigated.
#   - A click on the pattern's timeline cell selects its 255 bodies (drawn
#     as shadows with their dashed copies, sliced); Esc clears them.
#   - The window's edges are drawn through the bodies (mitcad#1956): the
#     copies counted, nothing meshed for them. The pattern's bodies,
#     selected with their feature in the timeline, are inspected through
#     what hides them (their dashed copies) and get no such copy.
#   - Drawn slowly on purpose (MITCAD_TEST_HIGHLIGHT_STEP_MS: one body's
#     highlights at a time, 40 ms apart), the window's highlights are cut
#     short: by Esc, by another window and by a click, each of which drops
#     what is left to draw ("View highlights dropped") and selects anew.
# The timings, the answers' times and the memory go to the report
# build/ui-large-selection-report.txt (under the git-ignored build/, never
# committed), written anew by each run. Where a slow answer's time went
# (mitcad#5721): an answer of a second or more lists the app's timed parts
# since its input (its "Timing" lines summed by part: frames, hovers, the
# window's selection); one still missing after UI_HANG_SECONDS (default 20)
# lists them so far and the app's threads that use the processor; and an
# app that does not answer in time is stopped with SIGABRT before the test
# fails, so that its crash report gives the stack of the thread that took
# the signal and its core dump every thread's (ui_keep_backtraces).
# Tests of their own: the same window and Esc on the large reported design,
# tools/ui-large-selection-reported-test.sh (mitcad#6061); the same steps on
# nested repeated components, and the occurrences a window takes,
# tools/ui-large-selection-nested-test.sh, and the quarters' windows on the
# reported design of GitHub #1799,
# tools/ui-large-selection-quarters-reported-test.sh (both mitcad#6178),
# which source this file for its functions.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-large-selection-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
source "$(dirname "$0")/ui-large-selection-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
# Named after the test that runs: this one, or the one that sources it.
NAME=$(basename "$0" -test.sh)
WORK=$(mktemp -d "$ROOT/build/$NAME.XXXXXX")
FILE=$WORK/pattern.mitcad
REPORT=$ROOT/build/$NAME-report.txt
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The view's timings (window pick, selection applied, shown) in the log.
export MITCAD_LOG_TIMING=1
# Without the origin's pick places, which nothing here reads: some hundred
# picks each time the view rested, minutes of them over a dense assembly,
# that a user's window does not make (mitcad#5721). What one pick costs is
# hovered at the end of select_all_and_clear.
export MITCAD_LOG_DATUM_PLACES=0
: > "$REPORT"

# report line: a line of the report (build/<test>-report.txt).
report() { echo "$*" >> "$REPORT"; }

# timings: the selection's timings logged since the mark, printed and
# written to the report (in place of the library's, which prints them).
timings() {
  local pattern line
  for pattern in '^Selected: ' '^Window pick named: ' '^Timing window pick: ' '^Timing window selection applied: ' \
    '^Timing window selection shown: ' '^Selection timing: ' '^View highlights merged: ' '^View highlights drawn: ' \
    '^Selection through the bodies: '; do
    line=$(last_new "$pattern")
    echo "     $line"
    report "  $line"
  done
}

# frames_drawn what [most]: the frames drawn since the mark (mitcad#6488), of
# the whole scene and over the kept scene (the immediate layers alone),
# printed and reported; more than `most` of the whole scene fail.
frames_drawn() {
  local lines whole kept
  lines=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep '^Timing frame: ')
  whole=$(grep -c 'whole scene$' <<< "$lines")
  kept=$(grep -c 'kept scene$' <<< "$lines")
  echo "     $1: $whole frame(s) of the whole scene, $kept over the kept scene"
  report "  frames: $whole of the whole scene, $kept over the kept scene"
  [ "$whole" -le "${2:-$whole}" ] || ui_fail "$1: $whole frames of the whole scene, not $2 at most"
}

# scene_bodies: the bodies the view draws ("View scene cost: <n> bodies of
# ...", the last one), 0 before any.
scene_bodies() {
  local line
  line=$(grep '^View scene cost: ' "$UI_LOG" | tail -1 | sed -nE 's/^View scene cost: ([0-9]+) bodies .*$/\1/p')
  echo "${line:-0}"
}

# merged_by_body what: a window's edges or faces are drawn as one object for
# each body, not one each (mitcad#6488: in components they were one each,
# thousands of them, and every slice of them cost a frame of the whole
# scene). Told where more were selected than the view has bodies.
merged_by_body() {
  local bodies picked drawn
  bodies=$(scene_bodies)
  picked=$(last_new '^Selected: ' | sed -nE 's/^Selected: ([0-9]+) (edges|faces) .*$/\1/p')
  [ -n "$picked" ] && [ "$bodies" -gt 0 ] && [ "$picked" -gt "$bodies" ] || return 0
  drawn=$(last_new '^View highlights merged: ' | sed -nE 's/^View highlights merged: [0-9]+ asked, ([0-9]+) drawn$/\1/p')
  [ -n "$drawn" ] && [ "$drawn" -le "$bodies" ] ||
    ui_fail "$1: $picked selected on at most $bodies bodies drawn as ${drawn:-$picked} objects"
  echo "ok   $1: $picked selected drawn as $drawn objects"
}

# memory: the app's resident and peak memory in MB ("<resident> <peak>").
memory() {
  local pid
  pid=$(xdotool getwindowpid "$UI_WINDOW" 2> /dev/null) || { echo "0 0"; return; }
  awk '/^VmRSS:/ { rss = $2 } /^VmHWM:/ { hwm = $2 } END { printf "%d %d\n", rss / 1024, hwm / 1024 }' \
    "/proc/$pid/status" 2> /dev/null || echo "0 0"
}

# memory_returned what selected: the memory the app gave back to the system
# since the mark, after the selection of the log line `selected` ("Selected:
# 7766 edges ...") was cleared (mitcad#6488), printed and reported: resident
# before and after, so that a growth names how much of it is in use ("none":
# it had grown by less than 64 MB). Settled before: the sync waits for it.
# An app that never gave any back by the time 200 items or more are cleared
# fails, as the first large selection cleared always does.
memory_returned() {
  local line items
  line=$(last_new '^Memory after a large selection: ')
  echo "     $1: $line"
  report "  $line"
  items=$(sed -nE 's/^Selected: ([0-9]+) .*$/\1/p' <<< "$2")
  [ "${items:-0}" -lt 200 ] || grep -q '^Memory after a large selection: ' "$UI_LOG" ||
    ui_fail "$1: the cleared highlights' memory was not given back"
}

# slow_parts what: the app's timed parts since the mark (its "Timing <part>:
# <ms> ms" lines, MITCAD_LOG_TIMING), summed by part, the costliest eight of
# at least 200 ms, printed and reported (mitcad#5721: where a slow answer's
# time went, a frame drawn, a hover, the window's selection).
slow_parts() {
  local parts
  parts=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -nE 's/^Timing ([^:]+): ([0-9]+)(\.[0-9]+)? ms.*$/\2\t\1/p' |
    awk -F'\t' '{ ms[$2] += $1; n[$2]++ }
      END { for (p in ms) if (ms[p] >= 200) printf "%d\t%s %d ms (%d times)\n", ms[p], p, ms[p], n[p] }' |
    sort -rn | head -8 | cut -f2 | paste -sd ';' - | sed 's/;/; /g')
  echo "     $1: timed parts: ${parts:-none of 200 ms}"
  report "  timed parts: ${parts:-none of 200 ms}"
}

# window_pid: the process of the app's window (not a helper process it
# started), or nothing.
window_pid() {
  xdotool getwindowpid "$UI_WINDOW" 2> /dev/null || true
}

# thread_ticks pid: each thread of the process, "<id>\t<name>\t<state>\t<ticks
# of processor time>", from /proc (the name in parentheses may hold spaces).
thread_ticks() {
  local stat
  for stat in /proc/"$1"/task/*/stat; do
    cat "$stat" 2> /dev/null
  done | sed -nE 's/^([0-9]+) \((.*)\) (.*)$/\1\t\2\t\3/p' |
    awk -F'\t' '{ split($3, f, " "); printf "%s\t%s\t%s\t%d\n", $1, $2, f[1], f[12] + f[13] }'
}

# busy_threads: the app's threads that used the processor over a second,
# the busiest first, at most eight, and always its window thread: "<name>
# <state> <ms>" (mitcad#5721: whether a slow answer waits for the window's
# own thread, the renderer's or a job's). From /proc: no debugger attaches
# (the system's ptrace rules forbid it).
busy_threads() {
  local pid tick
  pid=$(window_pid)
  [ -n "$pid" ] && [ -d "/proc/$pid/task" ] || { echo "none (no process)"; return; }
  tick=$(getconf CLK_TCK 2> /dev/null) || tick=100
  thread_ticks "$pid" > "$WORK/threads-before.tsv"
  sleep 1
  thread_ticks "$pid" | awk -F'\t' -v tick="$tick" -v main="$pid" '
    NR == FNR { before[$1] = $4; next }
    { used = ($4 - before[$1]) * 1000 / tick
      if (used > 0 || $1 == main) printf "%d\t%s%s %s %d ms\n", used, ($1 == main ? "window thread " : ""), $2, $3, used }' \
    "$WORK/threads-before.tsv" - | sort -rn | head -8 | cut -f2 | paste -sd ';' - | sed 's/;/; /g'
}

# hung what seconds: the app did not answer within the seconds: its timed
# parts so far and its busy threads printed and reported, then the app
# stopped with SIGABRT (its crash handler logs the stack of the thread that
# took the signal, and the core dump, which ui_keep_backtraces reads into
# <test>.crash-<n>.txt beside the log as the test fails, every
# thread's), and the test fails.
hung() {
  local pid threads
  report "$1: no answer within $2 s"
  slow_parts "$1"
  threads=$(busy_threads)
  echo "     $1: busy threads: $threads"
  report "  busy threads after $2 s: $threads"
  pid=$(window_pid)
  [ -n "$pid" ] || ui_fail "$1: the app did not answer within $2 s (its process not found)"
  echo "     $1: the app is stopped with SIGABRT for its threads' stacks"
  kill -ABRT "$pid" 2> /dev/null
  # Its dump written: the process ended (at most 30 s).
  for _ in $(seq 1 150); do
    kill -0 "$pid" 2> /dev/null || break
    sleep 0.2
  done
  ui_fail "$1: the app did not answer within $2 s"
}

# hover_middle what seconds: the pointer over the middle of the view, where a
# fitted design is densest: the app answers after each move, and each pick
# looked up the body of at most the items it found (mitcad#5721: it looked
# through every body shown again and again for each, half a second a pick
# over the reported design). The slowest hover is printed and reported.
hover_middle() {
  local at hovers slowest
  ui_mark
  for at in "50 50" "48 50" "52 52" "50 46"; do
    xdotool mousemove $(ui_view_at $at)
    settled "the pointer at ${at/ /%,}% over $1" "$2"
  done
  hovers=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    sed -nE 's/^Timing hover: ([0-9.]+) ms, ([0-9]+) item\(s\) under the pointer, ([0-9]+) object\(s\) looked up$/\1 \2 \3/p')
  [ -n "$hovers" ] || ui_fail "no hover was picked over $1"
  awk '$3 > $2 { bad = 1 } END { exit bad }' <<< "$hovers" ||
    ui_fail "a hover over $1 looked up more objects than the items it found: $hovers"
  slowest=$(sort -rn <<< "$hovers" | sed -n 1p)
  echo "ok   the slowest hover over $1 (ms, items, objects looked up): $slowest"
  report "slowest hover over $1 (ms, items, objects looked up): $slowest"
}

# settled what seconds: the app answers the sync key (ui_sync) within the
# seconds: it has handled the input before it and what that set going (the
# pick, the selection, its highlights' slices, a frame). The time is
# printed and reported, with the timed parts of an answer of a second or
# more (slow_parts); no answer after UI_HANG_SECONDS (default 20) prints
# the timed parts so far and the busy threads (busy_threads), and no
# answer within the seconds stops the app for its stacks (hung). An app
# that ended fails the test.
settled() {
  local before start i ms threads hang=${UI_HANG_SECONDS:-20}
  before=$(grep -c '^Sync [0-9]*$' "$UI_LOG")
  start=$(date +%s%N)
  xdotool key Pause
  for i in $(seq 1 $(($2 * 50))); do
    if [ "$(grep -c '^Sync [0-9]*$' "$UI_LOG")" -gt "$before" ]; then
      ms=$((($(date +%s%N) - start) / 1000000))
      echo "ok   $1: the app answered in $ms ms"
      report "$1: answered in $ms ms (memory $(memory | awk '{ printf "%d MB, peak %d MB", $1, $2 }'))"
      [ "$ms" -lt 1000 ] || slow_parts "$1"
      return 0
    fi
    [ "$i" = 50 ] && xdotool key --window "$UI_WINDOW" Pause 2> /dev/null
    [ $((i % 10)) = 0 ] && ui_crashed && ui_fail "$1: the app ended"
    if [ "$i" = $((hang * 50)) ]; then
      echo "note $1: no answer after $hang s"
      report "$1: no answer after $hang s"
      slow_parts "$1"
      threads=$(busy_threads)
      echo "     $1: busy threads: $threads"
      report "  busy threads after $hang s: $threads"
    fi
    sleep 0.02
  done
  hung "$1" "$2"
}

# select_all_and_clear what [seconds] (in place of the library's, which
# makes only the first window): a window over the whole view, then
# Esc; the timings of both printed. Then (mitcad#5721) a window over each
# quarter of the view, from a point on its left or right side to the
# middle (empty space beside a fitted design: a drag that starts on a body
# of a component would drag it; 30 % and 70 % of the height, moved clear of
# the orientation cube where the point lies on its corner, clear_of_cube,
# mitcad#6178; the lower ones clear of the axes in the corner, the bottom left
# one), the left ones from left to right, the right ones from right to left
# (which also take what they cross), each
# cleared with Esc, the app answering within the seconds (default 60)
# after each; the memory after the last no more than
# UI_SELECTION_GROWTH_MB (default 256) above the memory after the first.
# Last a window, another at once while the first one's highlights are
# drawn, and Esc: nothing stays selected, also after the view is navigated.
# With a third argument "quarters" the whole window is left out.
select_all_and_clear() {
  local limit=${2:-60} corner from_x from_y start selected first last grown
  report "--- $1"
  if [ "${3:-}" != quarters ]; then
    ui_mark
    ui_step "window over $1"               ui_view_drag 1 3 3 97 97
    expect_new_match "^Selected: [0-9]+ " "the window selected $1" 120
    expect_new_match "^Selection through the bodies: .*; [1-9][0-9]* copies, nothing meshed$"     "$1 drawn through the bodies, nothing meshed" 120
    ui_wait_idle
    ui_sync
    report "window over $1:"
    timings
    ui_mark
    ui_step "clear the selection (Esc)"    ui_key Escape
    ui_expect_new "Selected: nothing" "Esc cleared the selection" 60
    ui_sync
    report "Esc:"
    timings
  fi

  for corner in "3 30" "97 30" "3 70" "97 70"; do
    read -r from_x from_y <<< "$corner"
    start=$(clear_of_cube "$from_x" "$from_y") || ui_failed_within "$start"
    [ "$start" = "$corner" ] ||
      echo "     the window from $from_x%,$from_y% starts at ${start/ /%,}%, clear of the orientation cube"
    ui_mark
    ui_view_drag 1 ${start} 50 50
    expect_new_match "^Window pick named: " "a window from $from_x%,$from_y% to the middle over $1 picked" "$limit"
    settled "window from $from_x%,$from_y% over $1" "$limit"
    report "window from $from_x%,$from_y% over $1:"
    timings
    frames_drawn "window from $from_x%,$from_y%"
    merged_by_body "window from $from_x%,$from_y%"
    selected=$(last_new '^Selected: ')
    if [ "$selected" != none ] && [ "${selected#Selected: nothing}" = "$selected" ]; then
      ui_mark
      ui_key Escape
      ui_expect_new "Selected: nothing" "Esc cleared it" "$limit"
      settled "Esc after the window from $from_x%,$from_y%" "$limit"
      # The cleared scene, and at most a slice of highlights on its way.
      frames_drawn "Esc after the window from $from_x%,$from_y%" 2
      memory_returned "Esc after the window from $from_x%,$from_y%" "$selected"
    fi
    last=$(memory | cut -d' ' -f1)
    first=${first:-$last}
  done
  grown=$((last - first))
  echo "ok   memory after the quarters' windows: ${first} MB after the first, ${last} MB after the last"
  report "memory after the quarters' windows over $1: ${first} MB after the first, ${last} MB after the last"
  [ "$grown" -le "${UI_SELECTION_GROWTH_MB:-256}" ] ||
    ui_fail "the memory grew $grown MB over the quarters' windows over $1"

  # A window, another one at once (its highlights may still be drawn) and
  # Esc: nothing stays selected.
  start=$(clear_of_cube 97 30) || ui_failed_within "$start"
  ui_mark
  ui_view_drag 1 ${start} 50 50
  expect_new_match "^Window pick named: " "a window over the top right quarter of $1 picked" "$limit"
  ui_view_drag 1 3 70 50 50
  ui_key Escape
  settled "a window replaced by another and Esc over $1" "$limit"
  # A pick that waited for a job (the first window's card) would come after
  # it ends: the check waits for that end.
  ui_wait_idle
  ui_sync
  report "window replaced by another, Esc:"
  timings
  selected=$(last_new '^Selected: ')
  [ "$selected" = none ] || [ "$selected" = "Selected: nothing" ] ||
    ui_fail "after a window, another and Esc over $1: $selected"
  echo "ok   a window replaced by another and Esc left nothing selected"
  # The view navigated: nothing cleared comes back.
  ui_mark
  ui_view_drag 2 40 50 60 50
  xdotool mousemove $(ui_view_at 50 50) click 5 click 5
  ui_key F6
  settled "the view navigated after the clear over $1" "$limit"
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE '^Selected: [0-9]'; then
    ui_fail "a cleared selection came back as the view was navigated: $(last_new '^Selected: ')"
  fi
  echo "ok   nothing cleared came back as the view was navigated"
  hover_middle "$1" "$limit"
}

# Sourced by tools/ui-large-selection-nested-test.sh and
# tools/ui-large-selection-quarters-reported-test.sh: only the functions
# above.
[ "${BASH_SOURCE[0]}" = "$0" ] || return 0

cat > "$WORK/model.json" << 'JSON'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "rectangular_pattern",
    "objects": {"type": "bodies", "bodies": ["F2.b0"]},
    "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 16, "distance": 30},
    "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 16, "distance": 30},
    "distance_type": "spacing"}},
  {"expect": {"bodies": 256}}
]
JSON
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display

echo "--- Every edge of 256 bodies selected and cleared"
ui_start_app --open "$FILE"
ui_expect_log "Opened $FILE" "the pattern opened"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_sync
select_all_and_clear "every edge"
grep -E '^Selected: [0-9]+ edges' "$UI_LOG" > /dev/null || ui_fail "the window selected no edges"
echo "ok   $(grep -E '^Selected: [0-9]+ edges' "$UI_LOG" | tail -1 | cut -c1-40)"

echo "--- The pattern's 255 bodies selected and cleared"
ui_expect_log "Timeline RectangularPattern1 at" "the pattern's cell"
ui_mark
ui_step "click RectangularPattern1"      ui_click_logged "Timeline RectangularPattern1"
ui_expect_new "Selected: 255 bodies" "the pattern's bodies selected" 60
expect_new_match "^View body highlights: .+, " "the bodies' highlights drawn" 60
ui_sync
# Inspected through what hides them (their dashed copies): no copy of the
# selection through the bodies for them (OcctViewer::wantsSelectionThrough).
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE '^Selection through the bodies: body '; then
  ui_fail "the bodies inspected from the timeline got copies through the bodies"
fi
echo "ok   the inspected bodies get no copies through the bodies"
timings
ui_mark
ui_step "clear the selection (Esc)"      ui_key Escape
ui_expect_new "Selected: nothing" "Esc cleared the bodies" 60
ui_expect_new "View body highlights: none" "and their highlights"
ui_sync
timings
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "--- Highlights drawn slowly, cut short (Esc, another window, a click)"
export MITCAD_TEST_HIGHLIGHT_STEP_MS=40
ui_start_app --open "$FILE"
unset MITCAD_TEST_HIGHLIGHT_STEP_MS
ui_expect_log "Opened $FILE" "the pattern opened again"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_sync
# No ui_step around the windows and keys below: its sync would wait for
# every slice of the highlights.
ui_mark
ui_view_drag 1 3 3 97 97
expect_new_match "^Selected: [0-9]+ edges" "the window selected every edge" 60
ui_key Escape
ui_expect_new "View highlights dropped: " "Esc dropped the highlights not drawn yet" 30
ui_expect_new "Selected: nothing" "and cleared the selection" 30
ui_sync
ui_crashed && ui_fail "crashed after Esc"

ui_mark
ui_view_drag 1 3 3 97 97
expect_new_match "^Selected: [0-9]+ edges" "the window selected every edge again" 60
UI_MARK=$(wc -l < "$UI_LOG")
sleep 0.5 # not one gesture with the window before
ui_view_drag 1 3 3 50 97
ui_expect_new "View highlights dropped: " "another window dropped the first one's highlights" 30
expect_new_match "^Selected: [0-9]+ edges" "and selected the edges it holds" 60
UI_MARK=$(wc -l < "$UI_LOG")
sleep 0.5 # not one gesture with the window before
ui_view_click 50 50
ui_expect_new "View highlights dropped: " "a click dropped them too" 30
expect_new_match "^Selected: " "and selected what it hit, or nothing" 30
ui_sync
ui_mark
ui_step "clear the selection (Esc)"      ui_key Escape
ui_sync
ui_crashed && ui_fail "crashed while highlights were drawn"
ui_stop_app

echo "report: $REPORT"
ui_finish "UI large selection test"
