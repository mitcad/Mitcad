#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp
# check-all sources: app/framework/MoveToComponentDialog.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/components.rs core/model-commands/src/document/move_destination.rs
# check-all sources: core/model/src/document/move_features.rs core/model-api/src/move_features.rs tools/cli
# check-all sources: tools/ui-scripts/move-activate-destination.json
# check-all sources: tools/ui-scripts/move-activate-destination.mitcad-ui
# Move to Component's Activate destination after move (mitcad#3415,
# mitcad#3637) through the real UI
# (tools/ui-scripts/move-activate-destination.mitcad-ui), in the Floating
# and the Docked layout, on a design mitcad-cli makes
# (tools/ui-scripts/move-activate-destination.json): Sketch1 with its
# block in the root, Child:1 moved to (40, 10, 5), the root active.
# Sketch1 dragged onto Child:1 opens the Move to Component dialog:
#   - Unchecked (as each opening starts): the root stays active in the
#     Browser and the model, and the next feature (Offset Plane on the
#     active component's XZ) goes into the root.
#   - Checked: Child:1 is active in the Browser after the move, its own
#     undo step, and the next plane goes into Child, at (40, 20, 5) in the
#     design; Undo takes back the activation, then the move.
#   - Create New, checked: the new component under Child:1 is active and
#     the next plane goes into it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-activate-destination-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-move-activate-destination.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/move-activate-destination.mitcad
export MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/move-activate-destination.mitcad-ui
"$cli" run "$here/ui-scripts/move-activate-destination.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli run move-activate-destination.json failed'
  exit 1
}
ui_start_display

# run_layout <chrome>: the script in one layout, on a copy of the design.
run_layout() {
  mkdir -p "$work/$1"
  export MITCAD_TEST_WORK=$work/$1
  cp "$design" "$work/$1/move-activate-destination.mitcad"
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "--chrome=$1" \
    --open "$work/$1/move-activate-destination.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "move activate destination: driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Activated Child after the move' "the checked move activates Child ($1)"
  ui_expect_log 'Browser active component: Root/Child:1' "the Browser shows Child:1 active ($1)"
  ui_expect_log 'in the design: origin (40, 20, 5), normal (0, 1, 0)' \
    "the next plane after the checked move goes into Child ($1)"
  ui_expect_log 'TestDriver: done' "unchecked, checked and Create New moves and the next feature ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Move to Component activate destination'
