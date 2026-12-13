#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/ParameterDrop.cpp app/browser/ParameterDrop.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-drop-cue.mitcad-ui tools/ui-scripts/parameter-groups.json
# The drop frame of user parameters dragged in Edit Parameters (mitcad#4501,
# GitHub mitcad/Mitcad#1570) through the real UI, the input script
# tools/ui-scripts/parameter-drop-cue.mitcad-ui on the design of
# tools/ui-scripts/parameter-groups.json (three ungrouped user parameters),
# with the groups Cabinet and Cabinet/Doors made in the dialog:
#   - one parameter and two at once dragged onto the Model Parameters tab
#     (mitcad#4492: the model's parameters are no rows on User
#     Parameters): the frame cleared as the drag leaves, nothing moves;
#   - onto a group's row, onto a parameter's row in a group, onto the User
#     Parameters row and onto a nested group's row: allowed, the frame
#     cleared on the drop, the parameters moved there; one Undo restores
#     the last move.
# Linux only: the table's drag is Qt's own drag, whose loop on X11 takes
# the driver's posted pointer events; the Windows and macOS drag loops
# follow the system's pointer, which the driver does not move.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-drop-cue-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameter-drop-cue.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-drop-cue.mitcad-ui
"$cli" run "$here/ui-scripts/parameter-groups.json" --save "$work/parameter-drop-cue.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameter-drop-cue.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the parameter drop cue driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the parameter drop cue driver failed'; exit 1; }
ui_expect_log 'Parameters drop aim cleared: left' 'a drag that leaves the table clears the frame'
ui_expect_log 'Parameters drop aim group Cabinet: allowed' 'a group row takes one parameter with a green frame'
ui_expect_log 'Parameters moved to group Cabinet: width' 'the parameter dropped on the group is in it'
ui_expect_log 'Parameters drop aim parameter width: allowed' 'a parameter row in a group takes two parameters'
ui_expect_log 'Parameters moved to group Cabinet: depth, height' 'both go into its group'
ui_expect_log 'Parameters drop aim row User Parameters: allowed' 'the User Parameters row takes them'
ui_expect_log 'Parameters moved to User Parameters: depth, height' 'both leave their group'
ui_expect_log 'Parameters drop aim group Cabinet/Doors: allowed' 'a nested group row takes them'
ui_expect_log 'Parameters moved to group Cabinet/Doors: depth, height' 'both go into the nested group'
ui_expect_log 'Parameters drop aim cleared: dropped' 'a drop clears the frame'
ui_expect_log 'TestDriver: done' 'the drop frame shows where dragged parameters go and where they may not'
ui_finish 'UI Edit Parameters drop frame'
