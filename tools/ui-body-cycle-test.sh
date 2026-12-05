#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowBodyCycle.cpp app/framework/BodyCycle.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/MainWindow.cpp app/resources/layout/default.json app/framework/ShortcutDialog.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/body-cycle.mitcad-ui tools/ui-scripts/body-cycle.json
# Cycle Bodies (mitcad#3251, GitHub mitcad/Mitcad#900 and #903) through the
# real UI: the shared input script tools/ui-scripts/body-cycle.mitcad-ui
# (also run by tools/ui-windows-body-cycle-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/body-cycle.json): an opaque body, a body
# Transparent itself, a hidden body, and a component placed twice with a
# component nested in it, one placement Transparent itself. N steps through
# every shown placement once, each revealed in the Browser; V hides the
# focused one as one undo step; Highlight Only, Focused See-Through and
# Others See-Through; a pause with a hide and with an Isolate; the press
# after the last and End Cycle end it; the key given F7 in Keyboard
# Shortcuts.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-body-cycle-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-body-cycle.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/body-cycle.mitcad-ui
"$cli" run "$here/ui-scripts/body-cycle.json" --save "$work/body-cycle.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/body-cycle.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'body cycle driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Cycle Bodies ended: after the last body' 'the press after the last body ended the cycle'
ui_expect_log 'Cycle Bodies ended: End Cycle' 'End Cycle ended the cycle'
ui_expect_log 'Cycle Bodies step: others' 'the step choice'
ui_expect_log 'TestDriver: done' 'steps, V, the three steps and both ends of the cycle'
ui_finish 'UI body cycle'
