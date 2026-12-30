#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-slow-rename.mitcad-ui tools/ui-scripts/parameter-slow-rename.json
# A slow second click renames a user parameter in Edit Parameters, as on a
# Browser row (mitcad#3412), through the real UI in the Floating and the
# Docked layout: the shared input script
# tools/ui-scripts/parameter-slow-rename.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/parameter-slow-rename.json): the user
# parameters width and depth = width / 2.
#   - A first click on width's Name selects it and opens no editor.
#   - A second click on the selected Name after the double-click interval
#     opens one Name editor; the rename to w goes through the model and
#     depth's expression follows.
#   - A double-click on the selected Name still opens its editor, and no
#     second editor follows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-slow-rename-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-parameter-slow-rename.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-slow-rename.mitcad-ui
ui_start_display

# renames NAME DESIGN [app arguments]: the script's steps in one layout, on
# a design of its own.
renames() {
  local name=$1 design=$2
  shift 2
  echo "=== Slow second click rename, $name"
  "$cli" run "$here/ui-scripts/parameter-slow-rename.json" --save "$design" > "$work/cli-$name.log" 2>&1 ||
    { cat "$work/cli-$name.log"; ui_fail "$name: mitcad-cli: the design"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the slow rename driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the slow rename driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Editing parameter width name' "$name: the slow second click opens the Name editor"
  ui_expect_log 'Parameter width name: w = ' "$name: the parameter is renamed through the model"
  ui_expect_log 'Editing parameter w name' "$name: a double-click still opens the Name editor"
  ui_expect_log 'TestDriver: done' "$name: one editor for each gesture, none for the first click"
  local editors
  editors=$(grep -cE '^Editing parameter (width|w) name$' "$UI_LOG")
  if [ "$editors" = 2 ]; then
    echo "ok   $name: two Name editors in all (the slow click's and the double-click's)"
  else
    ui_fail "$name: $editors Name editors opened, 2 expected"
  fi
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  renames "Floating" "$work/floating.mitcad" --chrome=floating
fi
if ui_layout_part docked; then
  renames "Docked" "$work/docked.mitcad" --chrome=docked
fi
ui_finish 'UI Edit Parameters slow second click rename'
