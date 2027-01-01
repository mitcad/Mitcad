#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs
# check-all sources: core/fea/src/nonlinear.rs core/fea/src/sliding.rs core/fea/src/contact_analysis.rs
# check-all sources: tools/ui-scripts/simulate-self-contact.mitcad-ui tools/ui-scripts/simulate-self-contact.json
# A body that touches itself in a nonlinear study of that one body (mitcad#8099,
# app/COMMANDS.md "The Simulate workspace: contacts that open and slide, bolt
# preload"), the input script tools/ui-scripts/simulate-self-contact.mitcad-ui on
# a slotted block (tools/ui-scripts/simulate-self-contact.json): the contact made
# in the Contact panel, its row edited, undone; Solve; Results (the contact
# pressure and status at the last and the first load step).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-self-contact-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-self-contact.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-self-contact.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-self-contact.json" --save "$WORK/self-contact.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/self-contact.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate self-contact driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a body touching itself: the Contact panel, its row edited and undone, solve, contact pressure and status"
ui_finish "UI Simulate: a body touching itself"
