#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp
# check-all sources: app/browser/ParameterDraftMessage.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-add-button.mitcad-ui tools/ui-scripts/parameters-add-button.json
# The Parameters window's Add User Parameter button (mitcad#3269, GitHub
# mitcad/Mitcad#1053) through the real UI, the input script
# tools/ui-scripts/parameters-add-button.mitcad-ui on a design with forty
# user parameters that mitcad-cli makes
# (tools/ui-scripts/parameters-add-button.json):
#   - the button above the list scrolls the empty row at its end into view
#     and edits its Name; name, Tab, value, Enter make one parameter and the
#     next empty row takes the keyboard;
#   - User Parameters closed by hand is opened by the button;
#   - a taken name is still refused and kept; the button edits it again;
#   - a search or Only limited that hides the row: the button's tooltip
#     says it clears them, its click clears them, says so in the message
#     line and keeps the name typed in the row;
#   - one undo step per parameter, Undo taking the last one back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameters-add-button-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameters-add-button.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameters-add-button.mitcad-ui
"$cli" run "$here/ui-scripts/parameters-add-button.json" --save "$work/parameters-add-button.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameters-add-button.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the parameters add button driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the parameters add button driver failed'; exit 1; }
ui_expect_log 'Parameters add user parameter: the row scrolled into view; the new row in view' \
  'the button brings the empty row of a long list into view'
ui_expect_log 'Parameters add user parameter: User Parameters opened' 'the button opens User Parameters'
ui_expect_log 'Parameters add user parameter: the search cleared' 'the button clears the search'
ui_expect_log 'Created user parameter e1 = 5 mm (mm) in the new row' 'parameters typed after the button'
ui_expect_log 'TestDriver: done' 'the Add User Parameter button'
ui_finish 'UI Parameters window: the Add User Parameter button'
