#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSaveComponent.cpp app/commands/InspectCommands.cpp
# check-all sources: app/framework/TestDriverPointer.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/stale-item-queries.mitcad-ui tools/ui-scripts/stale-item-queries.json
# check-all sources: app/browser/BrowserController.cpp app/framework/TestDriverModel.cpp
# Queries of an item no longer in the model (mitcad#4158): a Section
# Analysis saved without an occurrence on a deleted body's face, edited;
# Save Component as Design… chosen from a menu whose component was deleted
# while it was open. Each refusal ends where it is asked and the
# application goes on (tools/ui-scripts/stale-item-queries.mitcad-ui).
# The same entry chosen while a job holds the model waits for the job
# instead of reading the document meanwhile (mitcad#5106).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-stale-item-queries-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-stale-item-queries.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/stale-item-queries.mitcad-ui
"$cli" run "$here/ui-scripts/stale-item-queries.json" --save "$work/stale-items.mitcad"
[ -f "$work/stale-items.mitcad" ] || { ui_fail 'stale item design creation failed'; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/stale-items.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'stale item queries driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'stale item queries driver failed'; exit 1; }
ui_expect_log 'Section Analysis: the saved plane left unpicked: ' 'the deleted plane is left to pick again'
ui_expect_log 'Menu entry Save Component as Design… waits until the model is idle' 'the entry chosen during a job waited for it'
ui_expect_log 'Save Component as Design refused: ' 'the deleted component refused in words'
ui_expect_log 'TestDriver: done' 'each refusal ended where it was asked and the application went on'
ui_finish 'UI queries of items no longer in the model'
