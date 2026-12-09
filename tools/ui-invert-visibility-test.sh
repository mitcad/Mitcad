#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowVisibility.cpp app/MainWindowSelection.cpp
# check-all sources: app/MainWindow.cpp app/resources/layout/default.json app/framework/ShortcutDialog.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/invert-visibility.mitcad-ui tools/ui-scripts/invert-visibility.json
# Invert Visibility and the quick selection filters (mitcad#3857, GitHub
# mitcad/Mitcad#1292) through the real UI: the input script
# tools/ui-scripts/invert-visibility.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/invert-visibility.json): a component and a body
# shown, a body hidden. F7 bound to Invert Visibility in Keyboard Shortcuts;
# F7 swaps what is shown and hidden and F7 again restores it exactly, also
# after an undo and with an isolation; Select Only Bodies picks a body,
# Unrestricted Selection still picks a face first, Select Only Faces a face.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-invert-visibility-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-invert-visibility.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/invert-visibility.mitcad-ui
"$cli" run "$here/ui-scripts/invert-visibility.json" --save "$work/invert-visibility.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/invert-visibility.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'invert visibility driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Visibility inverted: ' 'Invert Visibility swapped what is shown and hidden'
ui_expect_log 'Visibility restored: ' 'and its second use restored it'
ui_expect_log 'Selection filters: unrestricted' 'Unrestricted Selection set every filter'
ui_expect_log 'TestDriver: done' 'inversions, restores and quick filters checked'
ui_finish 'UI invert visibility'
