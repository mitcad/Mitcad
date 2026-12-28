#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPointer.cpp
# check-all sources: core/model/src/document/components.rs tools/cli
# check-all sources: tools/ui-scripts/paste-target.mitcad-ui tools/ui-scripts/paste-target.json
# Paste and Paste New check the Browser row they are chosen on
# (mitcad#3658, GitHub mitcad/Mitcad#1257) through the real UI, the shared
# input script tools/ui-scripts/paste-target.mitcad-ui (also run by
# tools/ui-windows-paste-target-test.ps1) on a design that mitcad-cli makes
# (tools/ui-scripts/paste-target.json), in the Floating and the Docked
# layout: on the row of the root or of another component that is not the
# active one, both are refused before anything is made, with the status
# saying to activate it first; on the active component's row the model's
# rule and its refusals are as before; after Activate Component on the
# root, Paste there makes the copy and Move/Copy places it, and Undo takes
# both back as one step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-paste-target-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-paste-target.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/paste-target.mitcad-ui
ui_start_display

# paste_target NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own.
paste_target() {
  local name=$1
  shift
  echo "=== Paste on a component that is not active, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/paste-target.json" --save "$files/paste-target.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/paste-target.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the paste target driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Status error: Could not paste into Root: it is not the active component.' \
    "$name: Paste on the root's row, not active, says to activate it"
  ui_expect_log 'Paste New of Base:1 into Root refused: not the active component' \
    "$name: Paste New on the root's row is refused before anything is made"
  ui_expect_log 'Paste New of Lid:1 refused: ' "$name: the model's own refusal on the active row"
  ui_expect_log ' at (50, 0, 0)' "$name: after Activate Component, Paste on the root places the copy"
  ui_expect_log 'TestDriver: quit' "$name: every step ran"
}

paste_target "Floating" --chrome=floating
if ui_layout_part docked; then
  paste_target "Docked" --chrome=docked
fi
ui_finish 'UI Paste on a component that is not active'
