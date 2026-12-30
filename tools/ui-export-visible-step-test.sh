#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/files/MainWindowSaveAsMesh.cpp
# check-all sources: app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp
# check-all sources: core/model/src/exchange.rs core/model/src/exchange/step_tree.rs tools/cli
# check-all sources: tools/ui-scripts/export-visible-step.mitcad-ui tools/ui-scripts/export-visible-step.json
# File > Export's Visible bodies for STEP AP214 and AP242 (mitcad#7494)
# through the real UI: the script tools/ui-scripts/export-visible-step.mitcad-ui
# on a model car that mitcad-cli makes (export-visible-step.json), in the
# Floating layout and in the Docked one: what the Bodies row starts with and
# keeps from type to type, from File > Export and from the context menus, a
# Display State, and nothing to write. The files written are read back: the
# shell and the canopy alone, by the state the track alone. (What a file
# holds of hidden parents and repeated components, and where, is
# cli.visible_step_export's.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-export-visible-step-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-export-visible-step.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/export-visible-step.mitcad-ui
"$cli" run "$here/ui-scripts/export-visible-step.json" --save "$work/car.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout" --open "$work/car.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the export's driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: Visible bodies offered and written for both STEP types"
  # Shell 80 x 40 x 20 and Canopy 30 x 20 x 10; by the state Track 200 x 10 x 2.
  cat > "$work/read.json" << EOF
[
  {"cmd": "import_file", "path": "$MITCAD_TEST_WORK/shown-ap214.step", "structure": "base", "wrap": false},
  {"expect": {"bodies": 2, "total_volume": 70000}},
  {"cmd": "import_file", "path": "$MITCAD_TEST_WORK/shown-ap242.step", "structure": "base", "wrap": false},
  {"expect": {"bodies": 4, "total_volume": 140000}},
  {"cmd": "import_file", "path": "$MITCAD_TEST_WORK/menu.step", "structure": "base", "wrap": false},
  {"expect": {"bodies": 6, "total_volume": 210000}},
  {"cmd": "import_file", "path": "$MITCAD_TEST_WORK/state.step", "structure": "base", "wrap": false},
  {"expect": {"bodies": 7, "total_volume": 214000}}
]
EOF
  "$cli" run "$work/read.json" > "$work/read.log" 2>&1 ||
    { cat "$work/read.log"; ui_fail "$layout: the STEP files hold other bodies than the shown ones"; }
  grep -q 'AUTOMOTIVE_DESIGN' "$MITCAD_TEST_WORK/shown-ap214.step" || ui_fail "$layout: not a STEP AP214 file"
  grep -q 'AP242_MANAGED' "$MITCAD_TEST_WORK/shown-ap242.step" || ui_fail "$layout: not a STEP AP242 file"
  echo "ok   $layout: the files hold the shell and the canopy, by the state the track"
done
ui_finish 'UI export of the visible bodies to STEP'
