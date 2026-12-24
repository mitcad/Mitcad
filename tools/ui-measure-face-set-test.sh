#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureSets.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/Command.hpp core/model/src/sheet/flat_dxf.rs core/model-api/src/analysis.rs
# check-all sources: tools/ui-scripts/measure-face-set.mitcad-ui tools/ui-scripts/measure-face-set.json
# Measure's face sets with Tangent Chain and a sheet's Flat Pattern
# (mitcad#5421, GitHub mitcad/Mitcad#1740) through the real UI: the input
# script tools/ui-scripts/measure-face-set.mitcad-ui on the design
# mitcad-cli makes of tools/ui-scripts/measure-face-set.json, a 2 mm
# bracket with two 90 degree bends and a hole. Under Bodies its Flat
# Pattern group gives the blank's Outer 382.619 mm and Inner 31.416 mm
# (checked here within 0.01 mm of the blank's 382.6194671 and 31.4159265
# from the logged values); with Tangent Chain one click takes the base's
# skin with both bends and both flanges, whose Boundary length is its Outer
# and the hole's Inner added (the bends' tangent lines left out, which
# would add 4 x 60 mm); a Ctrl + click on an outer edge gives the outer
# loop's edges, whose Total length is that Outer, and a Ctrl + click on
# one of them takes it out (one edge fewer, a shorter Total length); a
# face of the bracket shown flat is refused in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-face-set-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measure-face-set
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-face-set.mitcad-ui
"$cli" run "$here/ui-scripts/measure-face-set.json" --save "$work/bracket.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/bracket.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure face set driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure face set driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Measure Selection|^Inspect Measure' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the Flat Pattern group, the face set with Tangent Chain and its boundary loop'
# The values in mm as the result's log line gives them, unrounded.
flat=$(grep -E '^Inspect Measure: .*flat pattern 1 outer ' "$UI_LOG" | tail -1 |
  sed -E 's/.*flat pattern 1 outer ([0-9.]+), inner ([0-9.]+).*/\1 \2/')
faces=$(grep -E '^Inspect Measure: 5 faces, ' "$UI_LOG" | tail -1 |
  sed -E 's/.*boundary length ([0-9.]+), outer ([0-9.]+), inner ([0-9.]+)$/\1 \2 \3/')
# The outer loop's first measurement and the last one, with an edge out.
edge_lines=$(grep -E '^Inspect Measure: [0-9]+ edges, total length ' "$UI_LOG")
loops=$(printf '%s\n' "$edge_lines" | sed -n '1p;$p' |
  sed -E 's/^Inspect Measure: ([0-9]+) edges, total length ([0-9.]+)$/\1 \2/' | tr '\n' ' ')
[ -n "$flat" ] && [ -n "$faces" ] && [ -n "$loops" ] ||
  ui_fail "the values are not logged (Flat Pattern '$flat', faces '$faces', loops '$loops')"
read -r flat_outer flat_inner <<< "$flat"
read -r boundary outer inner <<< "$faces"
read -r loop_edges loop_length less_edges less_length <<< "$loops"
awk -v fo="$flat_outer" -v fi="$flat_inner" 'BEGIN {
  d1 = fo - 382.6194671058465; if (d1 < 0) d1 = -d1
  d2 = fi - 31.41592653589793; if (d2 < 0) d2 = -d2
  exit !(d1 <= 0.01 && d2 <= 0.01)
}' || ui_fail "the Flat Pattern's Outer $flat_outer and Inner $flat_inner are not the blank's 382.619 and 31.416 mm"
# The panel shows 3 decimals, so a sum of two shown values may differ from the
# shown total by up to 0.0015 mm (410.265 against 378.85 + 31.416).
awk -v b="$boundary" -v o="$outer" -v i="$inner" 'BEGIN {
  d = b - (o + i); if (d < 0) d = -d
  h = i - 31.41592653589793; if (h < 0) h = -h
  exit !(d <= 0.002 && h <= 0.01)
}' || ui_fail "the faces' Boundary length $boundary is not their Outer $outer and the hole's Inner $inner added"
awk -v l="$loop_length" -v o="$outer" -v n="$loop_edges" -v m="$less_edges" -v k="$less_length" 'BEGIN {
  d = l - o; if (d < 0) d = -d
  exit !(d <= 0.002 && m == n - 1 && k < l - 0.002)
}' || ui_fail "the outer loop's $loop_edges edges ($loop_length mm) are not the faces' Outer $outer mm, or taking one out left $less_edges edges ($less_length mm)"
echo "Flat Pattern: outer $flat_outer mm, inner $flat_inner mm; folded skin: boundary $boundary = outer $outer + inner $inner mm"
echo "Outer loop: $loop_edges edges, $loop_length mm; one taken out: $less_edges edges, $less_length mm"
ui_finish 'UI Measure face sets with Tangent Chain and the Flat Pattern'
