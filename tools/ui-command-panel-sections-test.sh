#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp app/OcctViewer.cpp
# check-all sources: app/commands/TablePatternCommands.cpp app/commands/SplitForBedCommands.cpp
# check-all sources: tools/ui-scripts/command-panel-sections.mitcad-ui tools/ui-scripts/command-panel-sections.json
# A command panel's folding sections (mitcad#2691) through the real UI, the
# shared steps tools/ui-scripts/command-panel-sections.mitcad-ui (also run
# by tools/ui-macos-command-panel-sections-test.sh) on the design mitcad-cli
# makes (tools/ui-scripts/command-panel-sections.json): Table Pattern's
# Placement folded at the start, a row left out by its dot before any pick;
# Split for Print Bed's Print bed folded with the bed in use on its line,
# the pieces and pins in their tones, the connector's labels by its kind.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-command-panel-sections-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-command-panel-sections.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/command-panel-sections.mitcad-ui
"$cli" run "$here/ui-scripts/command-panel-sections.json" --save "$work/command-panel-sections.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/command-panel-sections.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'command panel sections driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'sections folded and opened, rows left out by their dots, the pieces told apart'
ui_finish 'UI command panel sections'
