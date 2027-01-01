#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowSection.cpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: app/framework/SectionWorker.cpp app/framework/SectionPreview.cpp app/framework/CommandSession.cpp
# check-all sources: app/commands/InspectCommands.cpp app/files/MainWindowEditInPlace.cpp core/cpp/bridge/analysis.cpp
# check-all sources: core/model-api/src/analysis.rs tools/cli tools/ui-scripts/section-large-assembly.mitcad-ui
# Section Analysis on a large linked assembly edited in place (mitcad#8164,
# GitHub mitcad/Mitcad#2167): while a cut is worked out the view follows each
# newer distance at once, only the last is cut and measured, with the numbers
# of the same distance typed directly, and Esc shows the bodies whole again
# (tools/ui-scripts/section-large-assembly.mitcad-ui). The design is made
# here; the cuts are held back, so nothing here tells how long one takes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-large-assembly-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own cache folder, which ui_cleanup takes away with it.
work=$UI_CACHE/section-large-assembly
mkdir -p "$work"

# cylinder Z CENTER DIAMETER HEIGHT OPERATION: a cylinder up from z.
cylinder() {
  echo "{\"cmd\": \"add_feature\", \"def\": {\"type\": \"cylinder\", \"plane\": {\"type\": \"fixed\","
  echo "  \"origin\": [0, 0, $1], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]}, \"center\": $2,"
  echo "  \"diameter\": $3, \"height\": $4, \"operation\": $5}},"
}
# place COMPONENT X Y Z: another one of it.
place() {
  echo "{\"cmd\": \"copy_occurrence\", \"occurrence\": \"$1:1\", \"transform\": {\"translation\": [$2, $3, $4]}},"
}
root='{"cmd": "activate_component", "component": "C0"},'
{
  echo "["
  # The spindle from z = -80 to 60: collars every 14 mm, none ending at a
  # distance of the report, and a bore.
  echo '{"cmd": "create_component", "name": "Spindle"},'
  cylinder -80 '[0, 0]' 30 140 '"new_body"'
  for i in 0 1 2 3 4 5 6 7 8 9; do
    cylinder $((14 * i - 74)) '[0, 0]' $((40 + 2 * (i % 3))) 5 '"join", "participants": ["F1.b0"]'
  done
  cylinder -80 '[0, 0]' 12 140 '"cut", "participants": ["F1.b0"]'
  echo "$root"
  # Four hollow posts beside it.
  echo '{"cmd": "create_component", "name": "Post", "transform": {"translation": [40, 40, 0]}},'
  cylinder -80 '[0, 0]' 20 140 '"new_body"'
  cylinder -80 '[0, 0]' 14 140 '"cut", "participants": ["F13.b0"]'
  echo "$root"
  place Post -40 40 0
  place Post 40 -40 0
  place Post -40 -40 0
  # Four rows of 12 screws, one row across each distance of the report.
  echo '{"cmd": "create_component", "name": "Screw", "transform": {"translation": [-66, 70, -70]}},'
  cylinder 0 '[0, 0]' 5 12 '"new_body"'
  cylinder 12 '[0, 0]' 9 3 '"join", "participants": ["F15.b0"]'
  echo "$root"
  for z in -70 -54 -34 34; do
    for i in 0 1 2 3 4 5 6 7 8 9 10 11; do
      [ "$z $i" = "-70 0" ] || place Screw $((12 * i - 66)) 70 "$z"
    done
  done
  echo '{"cmd": "add_analysis", "name": "Section1", "def": {"type": "section", "plane": "xy", "offset": -64}},'
  echo '{"cmd": "set_analysis_visible", "name": "Section1", "visible": false},'
  echo '{"expect": {"bodies": 3, "instances": 53}}'
  echo "]"
} > "$work/axis.json"
cat > "$work/holder.json" << 'END'
[
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
    "length": 40, "width": 40, "height": 5, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "insert_component", "path": "axis.mitcad", "transform": [[1, 0, 0, 200], [0, 1, 0, 0], [0, 0, 1, 0]]}
]
END
"$cli" run "$work/axis.json" --save "$work/axis.mitcad" || exit 1
# The holder made in the same folder: the link is axis.mitcad.
(cd "$work" && "$cli" run holder.json --save "$work/holder.mitcad") || exit 1
export MITCAD_TEST_SECTION_DELAY_MS=4000
export MITCAD_TEST_INPUT=$here/ui-scripts/section-large-assembly.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'section large assembly driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the view follows the plane while a cut is worked out, and ends at the last one'
ui_finish 'UI Section Analysis on a large linked assembly edited in place'
