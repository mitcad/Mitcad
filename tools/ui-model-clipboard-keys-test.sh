#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowClipboardKeys.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/framework/KeyPosition.cpp
# check-all sources: app/sketch/SketchClipboard.cpp app/files/LockController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/model-clipboard-keys.mitcad-ui tools/ui-scripts/model-clipboard-keys.json
# check-all sources: tools/ui-scripts/model-clipboard-keys-owner.json
# The Copy and Paste keys of components and bodies (mitcad#6585) through the
# real UI: the shared input script
# tools/ui-scripts/model-clipboard-keys.mitcad-ui (its head says what each
# step checks) on a design that mitcad-cli makes
# (tools/ui-scripts/model-clipboard-keys.json), in the Floating layout with
# the root's Hybrid policy (the Docked one with the Assembly policy:
# tools/ui-model-clipboard-keys-docked-test.sh): a component in the view,
# two on their Browser rows, a body, the keys in the menus, a rename editor,
# an open sketch, a read-only window.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-model-clipboard-keys-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The layout this run checks: Floating, the default one. The Docked pass is
# a test of its own, tools/ui-model-clipboard-keys-docked-test.sh, which
# runs this script with docked.
UI_LAYOUT_PASS=${UI_LAYOUT_PASS:-floating}
# The design and the logs, written again by each run; a folder a layout, as
# the two tests may run at the same time.
work=$root/build/ui-model-clipboard-keys-$UI_LAYOUT_PASS
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/model-clipboard-keys.mitcad-ui
export MITCAD_TEST_STEP_MS=50
# The read-only window's design is one that another computer edits.
export MITCAD_DESIGN_LOCKS=1
ui_start_display

# clipboard_keys NAME POLICY [app arguments]: the script's steps in one
# layout, on a design whose root has the policy.
clipboard_keys() {
  local name=$1 policy=$2 files=$work
  shift 2
  echo "=== The Copy and Paste keys, $name, $policy"
  export MITCAD_TEST_WORK=$files
  sed "s/\"preset\": \"hybrid\"/\"preset\": \"$policy\"/" "$here/ui-scripts/model-clipboard-keys.json" \
    > "$files/design.json"
  "$cli" run "$files/design.json" --save "$files/model-clipboard-keys.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  cp "$here/ui-scripts/model-clipboard-keys-owner.json" "$files/owner.json"
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/model-clipboard-keys.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the clipboard keys driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Copied components: Base:1, Lid:1' "$name: Ctrl+C copies the two rows' components"
  ui_expect_log 'Pasted 2 components as one step' "$name: Ctrl+V pastes them, one undo step"
  ui_expect_log 'TestDriver: quit' "$name: every step ran"
}

if [ "$UI_LAYOUT_PASS" = docked ]; then
  clipboard_keys "Docked" assembly --chrome=docked
else
  clipboard_keys "Floating" hybrid --chrome=floating
fi
ui_finish 'UI Copy and Paste keys of components and bodies'
