#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp app/MainWindowContextMenu.cpp
# check-all sources: app/WindowManager.cpp app/framework/TestDriver.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: core/model/src/document/body_paste.rs core/model-api/src/body_paste.rs tools/cli
# check-all sources: core/model/src/document/component_paste.rs
# check-all sources: tools/ui-scripts/body-paste.mitcad-ui tools/ui-scripts/body-paste-library.json
# check-all sources: tools/ui-scripts/body-paste-plate.json
# Copy and Paste of bodies between designs (mitcad#4094) through the real
# UI, the shared input script tools/ui-scripts/body-paste.mitcad-ui, in the
# Floating and the Docked layout: a screw body and a nut's occurrence copied in
# one design window paste into another window's active component as two bodies
# at the same relative placement, Move/Copy places them, Combine cuts with
# them, Undo takes the paste back in one step and the design copied from does
# not change; an occurrence copied alone pastes as its body, and with Paste
# New as a component (mitcad#8101).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-body-paste-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-body-paste.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/body-paste.mitcad-ui
ui_start_display

# body_paste NAME [app arguments]: the script's steps in one layout, on new
# copies of both designs in a folder of their own.
body_paste() {
  local name=$1
  shift
  echo "=== Copy and Paste of bodies between designs, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/body-paste-library.json" --save "$files/library.mitcad" || exit 1
  "$cli" run "$here/ui-scripts/body-paste-plate.json" --save "$files/plate.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/library.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the body paste driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Copied bodies for a paste: 2 (Screw, Nut)' "$name: the screw and the nut copied in the library"
  ui_expect_log 'Placed 2 pasted bodies (Paste 2 Bodies)' "$name: pasted into the other design and placed"
  ui_expect_log 'Undo: Paste 2 Bodies' "$name: Undo takes the paste back in one step"
  ui_expect_log 'Paste of 1 copied bodies cancelled' "$name: the nut's occurrence pasted as its body, Cancel takes it back"
  ui_expect_log 'Undo: Paste New Nut:1' "$name: Paste New makes the component in one undo step"
  ui_expect_log 'TestDriver: quit' "$name: every step ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  body_paste "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  body_paste "Docked" --chrome=docked
fi
ui_finish 'UI Copy and Paste of bodies between designs'
