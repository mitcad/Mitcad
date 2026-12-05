#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/commands/FilletCommands.cpp
# check-all sources: tools/ui-scripts/fillet-preview-cancel.mitcad-ui tools/ui-scripts/fillet-wheel-busy.json tools/cli
# Cancel during a running Fillet preview (mitcad#3479) through the real UI,
# the input script tools/ui-scripts/fillet-preview-cancel.mitcad-ui on a
# cylinder that mitcad-cli makes (tools/ui-scripts/fillet-wheel-busy.json):
# Fillet on its top edge, Radius 3 mm, then a new radius whose preview the
# test's worker gate holds, and Esc while it computes: the preview stops,
# the command ends, the design is as it was (its volume, the undo stack,
# no unsaved change), and the next Fillet previews and OK makes it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-preview-cancel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-fillet-preview-cancel.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-preview-cancel.mitcad-ui
"$cli" run "$here/ui-scripts/fillet-wheel-busy.json" --save "$work/fillet-preview-cancel.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/fillet-preview-cancel.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'fillet preview cancel driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Computing preview cancelled after ' 'Esc stops the running Fillet preview'
ui_expect_log 'Command Fillet cancelled' 'Esc ends the Fillet command'
ui_expect_log 'Added Fillet' 'the next Fillet previews and OK makes it'
ui_expect_log 'TestDriver: done' 'Cancel during a running Fillet preview'
ui_finish 'UI Cancel during a running Fillet preview'
