#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildDeleteCommand.cpp app/framework/CommandSessionWholeThings.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionPicks.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/RibbonFit.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/BrowserController.cpp app/resources/layout/default.json
# check-all sources: app/MainWindowJointHighlight.cpp app/framework/JointHighlight.cpp
# check-all sources: core/model-build/src/operations.rs core/model-build/src/deletion.rs
# check-all sources: core/model/src/document/delete_set.rs core/model-api/src/delete_set.rs tools/cli
# check-all sources: tools/ui-build-connections-fixture.sh tools/ui-scripts/build-delete.mitcad-ui
# check-all sources: tools/ui-scripts/build-delete.json tools/ui-scripts/build-connections-library.json
# check-all sources: tools/ui-scripts/build-connections-profile.json tools/ui-scripts/build-connections-screw.json
# check-all sources: tools/ui-scripts/build-connections-plate.json
# The Build tab's Delete (mitcad#7845) through the real UI, with the
# connections test's synthetic library: the button at the tab's right end in
# a wide and a narrow window; a component, a body, a connection and a mount
# picked by clicks in the view and a mount in the timeline, two bodies of one
# name told apart in the hold-button list and the panel, a pick taken out
# again, what goes along and what stays in the panel, Cancel, Shift-click on
# OK, OK and Undo, the choice of the last OK at the next start, and the hole
# of a mount on a moved and turned profile, drawn in the profile's
# occurrence (mitcad#7941). The input script is
# tools/ui-scripts/build-delete.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-delete-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-connections-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-delete.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
make_build_connections_fixture "$cli" "$here/ui-scripts" "$work" build-delete > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log"; ui_fail 'mitcad-cli: the library and the design'; exit 1; }

# Panels remember their choices, as for a user (ui-test-lib.sh turns that
# off): Delete starts with what the last OK left under Pick.
export MITCAD_REMEMBER_PANEL_VALUES=1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-delete.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-delete.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the Delete driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Panel Delete OK Shift-clicked' 'a component, a body, a connection and two mounts deleted at once'
ui_expect_log 'TestDriver: done' 'Delete by clicks in the view and the timeline, Cancel, OK and Undo'
ui_finish "UI Build tab's Delete"
