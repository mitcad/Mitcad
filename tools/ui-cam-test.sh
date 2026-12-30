#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam app/view/CamToolpathOverlay.cpp app/view/CamStockOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-cam/src/document/cam/ core/model-api/src/cam.rs core/cam tools/cli
# CAM's CNC group on the Make tab (mitcad#1013, app/COMMANDS.md "The CNC
# group"), the shared input script tools/ui-scripts/cam.mitcad-ui (also run
# by tools/ui-windows-cam-test.ps1) on a block with a second sketch and a
# router (tools/ui-scripts/cam.json): New Setup, Facing, Contour, Pocket
# and Drill from their panels; Generate (every operation up to date and
# drawn: the moves of each operation's toolpath add up to the moves drawn);
# the block's height changed (every operation out of date, drawn muted);
# Simulate to the end (the stock as cut, shaded at the end by the material
# left); Post Process… to grbl (the dialog's notice that CAM is highly
# experimental; the file's first lines: the same notice as four comments,
# the setup's name, the tools, G90 G94 G17, G21, G54; every operation by its
# name; a manual tool change; M30 at the end); Machines and Tools… (a tool
# added); the Browser's CAM rows (an operation dragged, one suppressed, one
# opened in its panel). The moves are read once (mitcad#6622): Simulate's in
# its job, Generate's of the toolpaths that changed or start elsewhere. The
# saved design opened in a second start reads every one: its toolpaths are
# drawn as the first start drew them, whose Generates read a few at a time
# after a reorder, a suppression and edits.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam.mitcad-ui
# The user's machine library of the test's own.
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam.json" --save "$WORK/cam.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "setup, four operations, generate, out of date, simulate, post, tools and the Browser's rows"

# The toolpaths drawn after Generate: each operation's moves, and their sum
# the moves drawn.
read -r drawn counted operations < <(awk '
  /^CAM toolpath [^:]+: [0-9]+ moves/ { split($0, a, ": "); split(a[2], b, " "); sum += b[1]; n++; next }
  /^CAM toolpaths drawn: 4 operation\(s\), [0-9]+ moves$/ { split($0, c, ", "); split(c[2], d, " "); print d[1], sum, n; exit }
  /^CAM toolpaths drawn: / { sum = 0; n = 0 }
' "$UI_LOG")
[ -n "${drawn:-}" ] || ui_fail "no toolpaths drawn for four operations"
[ "$operations" = 4 ] || ui_fail "the toolpaths of $operations operations logged, not 4"
[ "$drawn" -gt 0 ] && [ "$drawn" = "$counted" ] || ui_fail "moves drawn $drawn, the operations' moves add up to $counted"
for name in "Facing 1" "Contour 1" "Pocket 1" "Drill 1"; do
  grep -qE "^CAM toolpath $name: [1-9][0-9]* moves \(rapid [0-9]+, feed [0-9]+, entry [0-9]+\), [1-9][0-9]* segments$" \
    "$UI_LOG" || ui_fail "no toolpath of $name drawn"
done
echo "ok   the toolpaths drawn: $drawn moves of four operations"

# Each Simulate read its operations' moves once, in its job: one read
# between the player's opening before it (or the log's start) and its own,
# which says how many operations it plays, and none after the last. However
# many times the script simulates.
read -r simulated misread < <(awk '
  /^CAM moves read of .* for Simulate: / {
    reads++
    if ($0 !~ /, in the job$/) outside = 1
    names = $0
    sub(/^CAM moves read of .* for Simulate: /, "", names)
    named = split(names, parts, ", ") - 1
    next
  }
  /^CAM player: .*, [0-9]+ operations, / {
    simulated++
    played = $0
    sub(/ operations, .*$/, "", played)
    sub(/^.*, /, "", played)
    if (reads != 1 || outside || named != played + 0) bad = bad " " simulated
    reads = outside = named = 0
  }
  END { if (reads > 0) bad = bad " after-the-last"; print simulated + 0, (bad == "" ? "none" : bad) }
' "$UI_LOG")
[ "$simulated" -gt 0 ] || ui_fail "no Simulate opened its player"
[ "$misread" = none ] ||
  ui_fail "Simulate number $misread of $simulated did not read its operations' moves once, in its job:
$(grep -E '^CAM moves read of .* for Simulate: |^CAM player: .* operations, ' "$UI_LOG")"
echo "ok   each Simulate read its moves once, in its job ($simulated)"
# Setup 1's toolpaths as drawn when the design was saved, for the second start.
KEPT=$(awk '/^CAM toolpath links of Setup 1: / { last = $0 } /^Saved .*cam[.]mitcad$/ { print last; exit }' "$UI_LOG")
[ -n "$KEPT" ] || ui_fail "no toolpaths of Setup 1 drawn before the design was saved"

# The program for grbl, written anyway (the post gate, H8): the two
# problems listed after the notice; without those lines, its first lines
# and every operation.
WRITTEN=$WORK/setup1.nc
[ -s "$WRITTEN" ] || ui_fail "no program written"
[ "$(sed -n 5p "$WRITTEN")" = "(WARNING: written although these safety checks failed.)" ] ||
  ui_fail "the program written anyway does not list its problems: $(head -9 "$WRITTEN")"
grep -q '^(- Pocket 1: the tool cuts into the part' "$WRITTEN" || ui_fail "the pocket's problem is not listed"
grep -q '^(- Drill 1: the tool cuts into the part' "$WRITTEN" || ui_fail "the drill's problem is not listed"
FILE=$WORK/setup1-checked.nc
# The program's code (setup sheets SS1d) follows the notice: one line.
[ "$(grep -cE '^\(MitCad program code [2-9A-HJ-NP-Z]{6}\)$' "$WRITTEN")" = 1 ] ||
  ui_fail "the program does not give its code once: $(head -7 "$WRITTEN")"
awk 'NR >= 5 && !done { if ($0 ~ /^\((WARNING: written|Find each in Simulate|MitCad program code|- |  )/) next; done = 1 } { print }' \
  "$WRITTEN" > "$FILE"
[ "$(sed -n 1p "$FILE")" = "(WARNING: MitCad CAM is highly experimental.)" ] ||
  ui_fail "the program does not start with the notice that CAM is experimental: $(head -4 "$FILE")"
sed -n 2,4p "$FILE" | grep -qvE '^\(.*\)$' && ui_fail "the notice is not four comments: $(head -4 "$FILE")"
[ "$(sed -n 5p "$FILE")" = "(Setup 1)" ] || ui_fail "the program does not name the setup after the notice: $(head -7 "$FILE")"
sed -n 6p "$FILE" | grep -qE '^\(T1 6 mm flat end mill' || ui_fail "the first tool is not listed: $(head -8 "$FILE")"
sed -n 7p "$FILE" | grep -qE '^\(T2 5 mm drill' || ui_fail "the second tool is not listed: $(head -8 "$FILE")"
[ "$(sed -n 8,10p "$FILE" | tr '\n' '|')" = "G90 G94 G17|G21|G54|" ] ||
  ui_fail "the header is not grbl's in millimeters: $(sed -n 8,10p "$FILE" | tr '\n' '|')"
for name in "Facing 1" "Contour 1" "Pocket 1" "Drill 1"; do
  grep -qxF "($name)" "$FILE" || ui_fail "no $name in the program"
done
grep -qx 'M0' "$FILE" || ui_fail "no stop for the drill's manual change"
[ "$(tail -1 "$FILE")" = "M30" ] || ui_fail "the program does not end with M30"
grep -q 'G20' "$FILE" && ui_fail "the program is in inches"
echo "ok   grbl's program: header, tools, four operations, the manual change, M30"

# The setup sheet written with the post (setup sheets SS5): beside the
# program, named after it, the program just posted marked, its code the
# program's, and the setup's two pictures in it as PNGs (SS4).
SHEET="$WORK/setup1 - setup sheet.html"
[ -s "$SHEET" ] || ui_fail "no setup sheet written beside the program"
CODE=$(sed -nE 's/^\(MitCad program code ([2-9A-HJ-NP-Z]{6})\)$/\1/p' "$WRITTEN")
grep -qF "<span class=\"code\">$CODE</span>" "$SHEET" || ui_fail "the sheet does not give the program's code $CODE"
grep -qF '<span class="this">This program</span>' "$SHEET" || ui_fail "the sheet does not mark the program just posted"
[ "$(grep -o 'src="data:image/png;base64,' "$SHEET" | wc -l)" = 2 ] ||
  ui_fail "the sheet does not have the setup's two pictures"
grep -q 'data-mitcad-picture=' "$SHEET" && ui_fail "a picture's place is left empty in the sheet"
echo "ok   the setup sheet beside the program: its code $CODE, marked, two pictures"

# The saved design in a new start, which keeps no lines yet: its Generate
# reads every operation, and draws what the first start drew.
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-all-read.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$WORK/cam.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM driver timed out in the second start"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the saved design generated again, every toolpath read"
READ=$(grep '^CAM toolpath links of Setup 1: ' "$UI_LOG" | tail -1)
[ "$READ" = "$KEPT" ] || ui_fail "the toolpaths kept are not drawn as those all read:
kept: $KEPT
read: $READ"
echo "ok   the toolpaths read a few at a time are drawn as all read at once"
ui_finish "UI CAM: the CNC group"
