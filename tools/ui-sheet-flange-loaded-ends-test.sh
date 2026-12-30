#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features core/model-leaves/src/features tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-loaded-ends.mitcad-ui tools/ui-scripts/sheet-flange-loaded-ends.json
# An edit in the Flange or Hem panel keeps a flange's run and relieve_ends,
# which the .f3d import sets and the panels do not show (mitcad#6442),
# through the real UI: the input script
# tools/ui-scripts/sheet-flange-loaded-ends.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-flange-loaded-ends.json). A
# flange and a flat hem that have both, their Length edited, still have
# both, with the volume of the whole run and its relief; a flange with run
# moved to At Edge, where the model refuses run, is built without it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-flange-loaded-ends-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-flange-loaded-ends.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-loaded-ends.mitcad-ui
design=$work/sheet-flange-loaded-ends.mitcad
"$cli" run "$here/ui-scripts/sheet-flange-loaded-ends.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet flange loaded ends driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Editing F4 with Flange' 'the flange opened in Flange'
ui_expect_log 'Editing F10 with Hem' 'the hem opened in Hem'
ui_expect_log 'TestDriver: done' 'run and relieve_ends kept by the edits, run left out at At Edge'
ui_finish 'UI sheet flange loaded ends'
