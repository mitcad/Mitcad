#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Ribbon.cpp app/framework/SelectionCreate.cpp app/MainWindowSelectionCreate.cpp
# check-all sources: app/resources/layout/default.json app/framework/TestDriverCommands.cpp
# check-all sources: app/framework/RibbonFit.cpp app/framework/RibbonLabels.cpp app/framework/CommandLayout.cpp app/translations
# check-all sources: tools/ui-scripts/simulate-bar.mitcad-ui tools/ui-scripts/simulate-bar-widest.mitcad-ui tools/ui-scripts/simulate.json
# check-all sources: tools/ui-scripts/simulate-bar-finnish.mitcad-ui
# The Simulate bar and card per study type (mitcad#5947, app/COMMANDS.md
# "Simulate: the bar and the card per study type"): the input script
# tools/ui-scripts/simulate-bar.mitcad-ui in the Floating and the Docked
# layout in a 1024 x 768 window: the buttons per tab, no menu arrow under a
# group of one command, disabled buttons and their tooltips before a study
# and before a solve, New Study's name and no Type choice, the card's "Add
# to study" row on the Static and the Thermal tab, a Browser edit showing
# the study's tab. In the Floating layout every Simulate tab fits 1024 px
# with its labels: the last "Ribbon collapsed" line of each says none, and no
# group is in its » (mitcad#6479). A last start runs
# tools/ui-scripts/simulate-bar-widest.mitcad-ui in Ukrainian, whose captions
# and labels are the widest of the languages: other groups collapse there,
# Solve is in sight on every tab. In no start does Solve collapse or go into
# the ». Two short starts in Finnish show External Flow, the last tab, from
# the folded ones (mitcad#7164,
# tools/ui-scripts/simulate-bar-finnish.mitcad-ui), one in each layout: each
# has a row of tabs of its own.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-bar-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-bar.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bar.mitcad-ui
  "$CLI" run "$here/ui-scripts/simulate.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the Simulate bar driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the Simulate bar driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the bar per tab, the disabled buttons' reasons, New Study's name, the card's Add to study row, a Browser edit on its tab"
  if [ "$chrome" = floating ]; then
    for tab in STATIC MODAL BUCKLING THERMAL THERMAL_STRESS NONLINEAR FATIGUE DROP VIBRATION TOPOLOGY \
      PRINT_STRENGTH AERODYNAMICS PROPELLER PUMP AIRFLOW; do
      last=$(grep "^Ribbon collapsed SIMULATE_$tab: " "$UI_LOG" | tail -n 1)
      [ "$last" = "Ribbon collapsed SIMULATE_$tab: none" ] ||
        ui_fail "$chrome: the $tab tab does not fit 1024 px with its labels ('${last:-no line}')"
      # Logged once a group went into the » (at the start, before the window
      # has its width); no line: none ever did.
      last=$(grep "^Ribbon more SIMULATE_$tab: " "$UI_LOG" | tail -n 1)
      [ "${last:-Ribbon more SIMULATE_$tab: none}" = "Ribbon more SIMULATE_$tab: none" ] ||
        ui_fail "$chrome: the $tab tab has groups in its » at 1024 px ('$last')"
    done
    echo "ok   $chrome: every Simulate tab fits 1024 px with its labels"
  fi
  solve_kept "$chrome"
  run_finnish "$chrome"
}

# Solve neither collapsed nor in the », at any width the window had.
solve_kept() {
  local line
  line=$(grep -E '^Ribbon (collapsed|more) SIMULATE_[A-Z_]+: (.*, )?SOLVE(,|$)' "$UI_LOG" | head -n 1)
  if [ -n "$line" ]; then
    ui_fail "$1: Solve left the toolbar ('$line')"
  else
    echo "ok   $1: Solve never collapsed"
  fi
}

# Solve in the widest language, in the Floating layout with the labels.
run_widest() {
  local name="floating, Ukrainian" last
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bar-widest.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome=floating --language=uk --open "$WORK/simulate-floating.mitcad"
  for _ in $(seq 1 300); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Simulate bar driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the Simulate bar driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the Solve button in sight on every Simulate tab at 1024 px"
  # The language is a case: the tab's other groups do not fit.
  last=$(grep '^Ribbon collapsed SIMULATE_NONLINEAR: ' "$UI_LOG" | tail -n 1)
  case $last in
  '' | *': none')
    ui_fail "$name: the Nonlinear tab fits, so nothing had to give way to Solve ('${last:-no line}')"
    ;;
  *) echo "ok   $name: the other groups give way ('$last')" ;;
  esac
  solve_kept "$name"
}

# The folded tabs in Finnish, External Flow shown from them (mitcad#7164), on
# the design run_layout made: a run without a layout has none of its starts.
run_finnish() {
  local chrome=$1 name="$1, Finnish"
  echo "--- $name"
  export MITCAD_TEST_LAYOUT=$chrome MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bar-finnish.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --language=fi --open "$WORK/simulate-$chrome.mitcad"
  for _ in $(seq 1 300); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Simulate bar driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the Simulate bar driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: External Flow shown from the folded tabs at 1024 px, Solve in sight"
  solve_kept "$name"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run_layout floating
fi
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_widest
fi
ui_finish "UI Simulate bar: the Simulate bar and card per study type in both layouts, Solve in sight in the widest language, the tabs in Finnish"
