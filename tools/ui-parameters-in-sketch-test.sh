#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowParameterEdits.cpp
# check-all sources: app/framework/Command.hpp app/framework/QuickAccessGroup.cpp app/framework/Ribbon.cpp
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearchRank.cpp
# check-all sources: app/view/NavigationBar.cpp app/browser/ParametersDialog.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/parameters-in-sketch.mitcad-ui tools/ui-scripts/parameters-in-sketch.json
# check-all sources: tools/cli
# Edit Parameters of the Manage tab and of Quick Access in an open sketch
# (mitcad#2951, GitHub mitcad/Mitcad#954) through the real UI, the input
# script tools/ui-scripts/parameters-in-sketch.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/parameters-in-sketch.json), with Edit
# Parameters added to Quick Access (quickAccess/items), in the Floating and
# then the Docked layout:
#   - the Quick Access button stays enabled in the sketch and opens the
#     table beside it; a change of the user parameter reshapes the sketch;
#   - with the Line tool active, the Manage tab's Edit Parameters button
#     opens it too; the navigation bar's pin is still the sketch's entry;
#   - the sketch stays open until Finish Sketch, the button enabled after.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameters-in-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameters-in-sketch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/parameters-in-sketch.mitcad-ui
"$cli" run "$here/ui-scripts/parameters-in-sketch.json" --save "$work/gap.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
# Edit Parameters after the default items of Quick Access, as Add to Quick
# Access in its row menu puts it.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[quickAccess]\nitems="menu.file,file.new_design,file.open,file.save,file.design_properties,file.print,edit.undo,edit.redo,solid.parameters"\n' \
  >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

# run_layout floating|docked: the script in that layout, to its end, on a
# fresh copy of the design.
run_layout() {
  echo "--- $1"
  cp "$work/gap.mitcad" "$work/$1.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the parameters driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the parameters driver failed"; exit 1; }
  ui_expect_log 'Parameters during sketch Sketch1' "$1: the Quick Access button opened the table beside the sketch"
  # (A fixed text: the script itself waits for the sketch's d1 45.000.)
  ui_expect_log 'Parameter gap expression: 45 mm = ' \
    "$1: the Manage tab's button opened it with the Line tool active"
  ui_expect_log 'TestDriver: done' "$1: Edit Parameters from Manage and Quick Access in an open sketch"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Edit Parameters from Manage and Quick Access in a sketch"
