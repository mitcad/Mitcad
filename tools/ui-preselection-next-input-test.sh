#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/commands/InspectCommands.cpp app/commands/SheetProcessCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/preselection-next-input.mitcad-ui tools/ui-scripts/preselection-next-input.json
# A selection made before a command and the input that takes the next
# click (mitcad#3168) through the real UI, the shared input script
# tools/ui-scripts/preselection-next-input.mitcad-ui (also run by
# tools/ui-windows-preselection-next-input-test.ps1 and
# tools/ui-macos-preselection-next-input-test.sh): Measure's Selection 2
# and Body 2, T-Nut Slot's Mating Plate, Fillet's Edges and Section
# Analysis's plane.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preselection-next-input-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-preselection-next-input.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/preselection-next-input.mitcad-ui
"$cli" run "$here/ui-scripts/preselection-next-input.json" --save "$work/bodies.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/bodies.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'preselection driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the next click goes to the input after a selection made before the command'
ui_finish 'UI selection before a command'
