#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/parameter_groups.rs core/model-api/src/parameter_groups.rs
# check-all sources: tools/ui-scripts/parameter-group-add.mitcad-ui tools/ui-scripts/parameter-group-add.json
# A group's Add User Parameter in Edit Parameters (mitcad#4495, GitHub
# mitcad/Mitcad#1575) through the real UI, the shared input script
# tools/ui-scripts/parameter-group-add.mitcad-ui (also run by the Windows
# and macOS wrappers) on a design that mitcad-cli makes
# (tools/ui-scripts/parameter-group-add.json): two groups named Bracket
# (one inside Frame), an empty group and an ungrouped parameter.
#   - A closed group's context menu Add User Parameter opens it and edits
#     an empty row at its top; Enter makes the parameter in that group,
#     sorted there and selected.
#   - The same leaf name in another group: the row goes by the full path;
#     leaving the row makes the parameter there.
#   - An empty group; Edit Formula… makes the parameter in it.
#   - A group's unfinished row is kept while the button's row at the end
#     of User Parameters makes a parameter; finished later in its group.
#   - Move to Group moves a saved parameter; one undo step each, Undo and
#     Redo take a parameter and its group back and again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-group-add-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameter-group-add.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-group-add.mitcad-ui
"$cli" run "$here/ui-scripts/parameter-group-add.json" --save "$work/parameter-group-add.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameter-group-add.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the parameter group add driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the parameter group add driver failed'; exit 1; }
ui_expect_log 'Parameters add user parameter in group Bracket: group Bracket opened' 'a closed group opens for its new row'
ui_expect_log 'Created user parameter angle = 30 mm (mm) in the new row of group Bracket' 'Enter makes the parameter in the group'
ui_expect_log 'Created user parameter zeta = 5 mm (mm) in the new row of group Frame/Bracket' 'the full path tells the groups apart'
ui_expect_log 'in the new row of group Empty' 'Edit Formula makes the parameter in the empty group'
ui_expect_log 'Parameters new row in group Bracket: unit mm, at the top, typed half = ' 'the unfinished row is kept'
ui_expect_log 'Created user parameter tail = 3 mm (mm) in the new row' 'the button still uses the row of User Parameters'
ui_expect_log 'Created user parameter half = 50 mm (mm) in the new row of group Bracket' 'the kept row is finished in its group'
ui_expect_log 'TestDriver: done' 'a group context menu adds user parameters in the group'
ui_finish 'UI Edit Parameters: Add User Parameter in a group'
