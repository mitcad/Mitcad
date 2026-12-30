#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_lines.rs
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src geometry/src/drawing.cpp
# check-all sources: tools/ui-scripts/drawing-revolved-section.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-revolved-section.json
# A revolved cross-section made with the Section View tool with two clicks
# and no placing click (mitcad#4013, follow-up of mitcad#3892) through the
# real UI: the input script tools/ui-scripts/drawing-revolved-section.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/drawing-revolved-section.json: a block and its front
# view): Section View with Placement Revolved, the line's two clicks on the
# front view make the section on its line at once; Undo takes it away.
# Before the clicks (mitcad#4032): Placement offers Revolved only while the
# Cut is Straight (Offset Section and Angled Section leave it out, Removed
# chosen instead).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-revolved-section-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-revolved-section.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-revolved-section.mitcad-ui
printf '%s\n' '{"query": "drawing", "drawing": "D1", "geometry": false}' > "$work/views-query.json"
"$cli" run "$here/ui-scripts/drawing-revolved-section.json" --save "$work/block.mitcad" \
  --query "$work/views-query.json" "$work/views.json" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

# The sheet points the script clicks (mm), from where the drawing query
# places the front view (third angle, looking along +Y): the block's (x, z)
# at its place plus (x, z) times its scale.
points=$(python3 -I -c '
import json, sys
sheet = json.load(open(sys.argv[1]))["sheets"][0]
views = {v["id"]: v for v in sheet["views"]}
front = views[1]
assert front.get("direction") == "front" and not front.get("rotation"), front
def at(view, u, v):
    return "%.3f %.3f" % (view["place"][0] + view["scale"] * u, view["place"][1] + view["scale"] * v)
# An upright line across the block (x 0 to 60, z 0 to 30) at x = 30.
print(at(front, 30, 5), at(front, 30, 25))
' "$work/views.json") || ui_fail 'the views of the drawing not read'
read -r S1_X S1_Y S2_X S2_Y <<< "$points"
[ -n "${S2_Y:-}" ] || ui_fail "the sheet points not worked out: $points"
export S1_X S1_Y S2_X S2_Y
echo "ok   a block and its front view (the line from $S1_X, $S1_Y to $S2_X, $S2_Y)"
ui_start_display

ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/block.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "revolved section driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"placement":"revolved"' "the revolved cross-section made"
ui_expect_log 'TestDriver: done' "made with two clicks, no placing click, and undone"
UI_RUNNER=""
ui_finish 'UI drawing revolved section'
