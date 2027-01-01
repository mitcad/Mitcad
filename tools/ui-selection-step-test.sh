#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSelectionStep.cpp app/framework/SelectionStep.hpp app/OcctViewer.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/MenuBarReveal.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSelection.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-step.mitcad-ui tools/ui-scripts/selection-step.json
# Select Parent and Select Child (mitcad#5212) through the real UI: the
# shared input script tools/ui-scripts/selection-step.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/selection-step.json): a root body and
# a component placed twice with a component nested in it. An edge stepped up by
# Ctrl+Shift+wheel to its body, the nested occurrence, the top-level one and
# the top, and back down; the wheel without the keys steps nothing; a root
# body's face through the command search; a face of the component placed twice
# through the selection card's arrows (the occurrence it was picked in);
# another selection ends the way back; a command's panel keeps the wheel. Alt
# and Alt+Shift (mitcad#8142): the highlight follows the keys with the pointer
# still, a click takes the body or its component in the placement clicked,
# Ctrl adds, no menu opens, and in Shell Alt + click gives the body.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-step-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selection-step.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-step.mitcad-ui
"$cli" run "$here/ui-scripts/selection-step.json" --save "$work/selection-step.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/selection-step.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'selection step driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Select Parent: 1 component to 1 component' 'the nested occurrence stepped up to the top-level one'
ui_expect_log 'Select Child: 1 body to 1 edge' 'the wheel walked back down to the edge'
ui_expect_log 'Selection card Select Parent' 'the card arrow stepped up'
ui_expect_log 'TestDriver: done' 'edges, faces, bodies and occurrences stepped up and down'
ui_finish 'UI selection step'
