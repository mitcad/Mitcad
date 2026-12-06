#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserMaterialMenu.cpp app/browser/BrowserController.cpp app/print/MaterialTargets.cpp
# check-all sources: app/commands/MaterialCommands.cpp app/framework/CommandPanel.cpp core/model-api/src/material_targets.rs tools/cli
# check-all sources: tools/ui-scripts/material-choose-bodies.mitcad-ui tools/ui-scripts/material-choose-bodies.json
# Material ▸ on a local component of mixed bodies (mitcad#3485, follow-up
# of mitcad#3365) through the real UI: a component with a hidden body whose
# material a binding drives, a child component and two occurrences. The
# question's Cancel writes nothing; Choose Bodies… starts the Material tool
# with every body picked and the material chosen, Esc there writes nothing,
# a subset assigned with OK is one undo step; Assign to All gives the
# component's own bodies, each once, never the child component's; Undo
# brings back the assignments and the binding
# (tools/ui-scripts/material-choose-bodies.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-material-choose-bodies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-material-choose-bodies.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/material-choose-bodies.mitcad-ui
"$cli" run "$here/ui-scripts/material-choose-bodies.json" --save "$work/bracket.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli could not make the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/bracket.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'Choose Bodies driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'the question, Choose Bodies…, a subset, Assign to All and Undo'
ui_finish 'UI Material Choose Bodies'
