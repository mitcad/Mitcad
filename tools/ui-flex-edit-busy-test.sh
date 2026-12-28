#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/flex/FlexEditController.cpp app/flex/FlexEditController.hpp app/MainWindowFlexEdit.cpp
# check-all sources: app/MainWindow.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/TestDriverModel.cpp
# check-all sources: tools/ui-scripts/flex-edit-busy.mitcad-ui tools/cli
# A Flex item's next end node added while the model still refines the
# display meshes of the session's last preview (mitcad#3092, app/COMMANDS.md
# "Flex editing") through the real UI, the input script
# tools/ui-scripts/flex-edit-busy.mitcad-ui, on the design of
# tools/ui-flex-edit-test.sh that mitcad-cli makes: in Flex1's edit session
# the "+" at the end armed, the first end node added with its preview's
# refinement held by the test's worker gate (hold-model-display), and the
# next one clicked meanwhile. The edit that click begins reads no document
# while the job computes it: the end ports read before stay and are read
# again once the model is idle. (Before, the read stopped the app with "the
# document was read while a job computes it": ui-flex-edit failed so now
# and then when its click came during that refinement.) Then, in the session
# opened again, Delete pressed during such a refinement: the node in hand is
# deleted (mitcad#6235; before, the key was lost).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-flex-edit-busy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-flex-edit-busy.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

cat > "$work/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [20, 20], "length": 40, "width": 30, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "flex",
    "item": {"name": "Hose 6", "section": {"type": "round", "diameter": 6}, "bend_radius": 10},
    "nodes": [
      {"id": "n1", "at": [-10, 35, 30]},
      {"id": "n2", "at": [40, 35, 20], "on": {"body": "F1.b0", "face": "F1:top"}},
      {"id": "n3", "at": [90, 35, 30]}]}},
  {"cmd": "add_feature", "def": {"type": "flex",
    "item": {"name": "Hose 6", "section": {"type": "round", "diameter": 6}, "bend_radius": 10},
    "nodes": [
      {"id": "n1", "at": [70, 45, 4]},
      {"id": "n2", "at": [88, 45, 4]}]}},
  {"expect": {"feature": "Flex1", "status": "ok"}},
  {"expect": {"feature": "Flex2", "status": "ok"}}
]
EOF
"$cli" run "$work/model.json" --save "$work/hose.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/flex-edit-busy.mitcad-ui
ui_start_display
# Docked: the panel beside the view, so that the script's click in the view
# lands on the view.
if ui_layout_part docked; then
  ui_start_app --ui=qt --no-mcp --chrome=docked --open "$work/hose.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
  wait "$UI_RUNNER" || {
    cat "$UI_LOG" >&2
    ui_fail "the driver failed"
  }
  UI_RUNNER=""
  ui_expect_log 'Preview Flex: refining the display meshes' "the first end node's preview refined in a job of its own"
  ui_expect_log 'Flex edit: end ports read once the model is idle' "the next node's edit did not read the busy document"
  ui_expect_log 'Flex edit: end ports read, ' "the ports read once the job was let go"
  ui_expect_log 'Flex: Flex handles: delete n4 taken' "Delete during the refinement taken once the job was let go"
  ui_expect_log 'TestDriver: done' "the next end node added and a node deleted while the display refinement runs"
  # The app's message at the start of its line: the driver's logged step
  # (expect-never '...') only names it.
  if grep -q "^The document was read while a job computes it" "$UI_LOG"; then
    ui_fail "the document was read while a job computed it"
  fi
fi
ui_finish "UI Flex end node added while the model refines the display"
