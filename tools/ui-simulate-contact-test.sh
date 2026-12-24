#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model/src/document/simulation_bolts.rs
# check-all sources: core/model-api/src/simulation.rs core/fea tools/cli
# The Simulate workspace's contacts that open and slide and bolt preload
# (mitcad#3278, app/COMMANDS.md "The Simulate workspace: contacts that open and
# slide, bolt preload"), the input script
# tools/ui-scripts/simulate-contact.mitcad-ui on a base plate with a block
# on it (tools/ui-scripts/simulate-contact.json): New Study of both bodies
# (their touching faces found as a bonded contact); the contact made a
# friction contact in the Contact panel; Fixed and Pressure; Bolt Preload, a
# connector from the block's top to the base's top; Study Material; Check
# ready; Solve (the preload and the load case); Results (the preload's
# contact pressure, kept); the Browser's rows of the bolt (opened in its
# panel) and the contact (suppressed, back on Undo).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-contact-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-contact.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-contact.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-contact.json" --save "$WORK/simulate-contact.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-contact.mitcad"
# Longer than the script's own wait for its solve (900 s).
for _ in $(seq 1 6000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate contact driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a study of two bodies, a friction contact, a bolt connector, check, solve, results and the Browser's rows"

# What the solve and the results said.
grep -qE '^Simulation solved Static1: 2 load case[(]s[)], solved$' "$UI_LOG" ||
  ui_fail "the study with a bolt was not solved with its preload and its load case"
echo "ok   a study with a friction contact and a bolt connector solved: the preload and the load case"
grep -qE '^Simulation results kept: Simulation results overlay: Static1 +Preload contact_pressure, ' "$UI_LOG" ||
  ui_fail "the preload's contact pressure was not shown"
echo "ok   the preload's contact pressure shown"
ui_finish "UI Simulate: contacts that open and slide, bolt preload"
