#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/Sketch3dPalette.cpp app/sketch/Sketch3dPalette.hpp app/sketch/Sketch3dModel.cpp
# check-all sources: app/sketch/Sketch3dModel.hpp app/sketch/Sketch3dEdit.cpp app/sketch/Sketch3dEdit.hpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dEditing.cpp
# check-all sources: app/MainWindowSketch3d.cpp app/MainWindow.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/sketch3d-axes.mitcad-ui tools/ui-scripts/sketch3d-axes.json
# check-all sources: tools/cli core/sketch core/solver core/model core/model-commands core/model-leaves core/model-cam core/model-api
# Axis alignment and dimension labels of a 3D sketch (mitcad#2662) through
# the real UI, the input script tools/ui-scripts/sketch3d-axes.mitcad-ui on
# a design that mitcad-cli makes (tools/ui-scripts/sketch3d-axes.json: a 3D
# sketch on a plane turned 30 degrees about X): the palette's axis rows name
# the sketch's and the design's axes; the SKETCH tab's Horizontal/Vertical
# is refused naming them; the pointer over an axis button draws its guide
# through the selected line, Design Z upright on the screen in the views
# from the right and the front, Sketch Y slanted with the plane; Align
# Design Z holds the line while its length is typed and after the sketch is
# opened again; each saved dimension's label shows the list's value beside
# what it measures, follows the turned view and goes with its dimension.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-axes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch3d-axes.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-axes.mitcad-ui
"$cli" run "$here/ui-scripts/sketch3d-axes.json" --save "$work/sketch3d-axes.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch3d-axes.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail '3D sketch axes driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '3D sketch axis rows: Sketch axes; Design axes' 'the axis rows name the sketch'"'"'s and the design'"'"'s axes'
ui_expect_log 'sketch.constraint.horizontal_vertical: in a 3D sketch, Align lines along' \
  'Horizontal/Vertical names where a 3D sketch aligns lines'
ui_expect_log '"Offset 1, Delta X: (4.0000 mm)" at ' 'the driven Delta X has its label, in brackets'
ui_expect_log '3D sketch edit align_design_z: done' 'Align Design Z was applied'
ui_expect_log '"Length 1: 40.0000 mm" at ' 'the label follows the length typed'
ui_expect_log 'TestDriver: done' 'the alignment and the labels were checked'

# The guides on the screen: Design Z upright in the views from the right
# and the front (each line logged after the view turned), Sketch Y slanted
# with the plane in the view from the right.
guides() {
  grep -oE "3D sketch axis guide $1 on c3 from -?[0-9]+,-?[0-9]+ to -?[0-9]+,-?[0-9]+" "$UI_LOG" |
    sed -E 's/.* from (-?[0-9]+),(-?[0-9]+) to (-?[0-9]+),(-?[0-9]+)$/\1 \2 \3 \4/'
}
upright=$(guides 'Design Z' | awk 'function abs(v) { return v < 0 ? -v : v }
  { n++; if (abs($1 - $3) > 2 || abs($2 - $4) < 100) bad++ }
  END { print (n > 0 && bad == 0) ? "yes" : "no: " n " lines, " bad + 0 " not upright" }')
[ "$upright" = yes ] || ui_fail "the Design Z guide is not upright in the side views ($upright)"
echo "ok   the Design Z guide is upright in the views from the right and the front"
slanted=$(guides 'Sketch Y' | awk 'function abs(v) { return v < 0 ? -v : v }
  { n++; if (abs($1 - $3) < 40 || abs($2 - $4) < 20) bad++ }
  END { print (n > 0 && bad == 0) ? "yes" : "no: " n " lines, " bad + 0 " not slanted" }')
[ "$slanted" = yes ] || ui_fail "the Sketch Y guide does not follow the tilted plane ($slanted)"
echo "ok   the Sketch Y guide follows the tilted plane"

# Each label beside what it measures, whatever the view (from the views
# fitted to the design on, where nothing it measures is out of sight).
beside=$(sed -n '/3D sketch axis guide: align_y/,$p' "$UI_LOG" |
  grep -oE '3D sketch dimension label k[0-9]+ ".*" at -?[0-9]+,-?[0-9]+ to -?[0-9]+,-?[0-9]+; measures at -?[0-9]+,-?[0-9]+' |
  sed -E 's/.* at (-?[0-9]+),(-?[0-9]+) to (-?[0-9]+),(-?[0-9]+); measures at (-?[0-9]+),(-?[0-9]+)$/\1 \2 \3 \4 \5 \6/' |
  awk '{ dx = $5 < $1 ? $1 - $5 : ($5 > $3 ? $5 - $3 : 0); dy = $6 < $2 ? $2 - $6 : ($6 > $4 ? $6 - $4 : 0)
         n++; if (dx > 80 || dy > 80) bad++ }
       END { print (n > 0 && bad == 0) ? "yes" : "no: " n " lines, " bad + 0 " away from their geometry" }')
[ "$beside" = yes ] || ui_fail "a dimension label is not beside what it measures ($beside)"
echo "ok   each dimension label stays beside what it measures"

# What a person reads has no id, topological name or coordinate (the
# agents' part before "| shown:" keeps them).
if grep -E '[|] shown: .*([pck][0-9]+([^0-9]|$)|[EV][{]|F[0-9]+[.:]|[0-9][.][0-9]+, -?[0-9])' "$UI_LOG"; then
  ui_fail 'a shown text has an id, a topological name or a coordinate'
fi
echo "ok   no shown text has an id, a topological name or a coordinate"
ui_finish 'UI 3D sketch axes'
