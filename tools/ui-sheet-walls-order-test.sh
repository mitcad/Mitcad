#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp tools/ui-scripts/sheet-walls-order.mitcad-ui
# check-all sources: app/framework/TestDriverWindowFit.cpp
# check-all sources: tools/ui-scripts/sheet-walls.json tools/cli
# Sheet Walls right below Operation in Extrude and Revolve (mitcad#3729,
# GitHub #1279), and Operation right below Profiles (mitcad#5244), through
# the real UI in the Floating and the Docked layout: the shared input
# script tools/ui-scripts/sheet-walls-order.mitcad-ui on the design of
# tools/ui-scripts/sheet-walls.json, which mitcad-cli makes (sheet metal,
# and a bracket whose Extrude cut of its own component was saved before
# Sheet Walls). A new Extrude and a new Revolve show Operation whole in
# sight as the panel opens; their cuts show Profiles, Operation, Sheet
# Walls, Start (Revolve: Axis) and the Affected components in that order;
# Extrude1, edited, shows Profiles, Operation, Sheet Walls, Start and Local
# Bodies, and Escape leaves it as it was.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-walls-order-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-walls-order.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-walls-order.mitcad-ui
design=$work/sheet-walls.mitcad
"$cli" run "$here/ui-scripts/sheet-walls.json" --save "$design" || exit 1
ui_start_display

# order NAME [app arguments]: the script's steps in one layout.
order() {
  local name=$1
  shift
  echo "=== Sheet Walls order, $name"
  ui_start_app --ui=qt --no-mcp "$@" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Sheet Walls order driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Extrude: Operation = Cut' "$name: a new Extrude set to Cut"
  ui_expect_log 'Revolve: Operation = Cut' "$name: a new Revolve set to Cut"
  ui_expect_log 'TestDriver: done' "$name: Operation right below Profiles, Sheet Walls right below Operation, Extrude1 as it was"
}

order "Floating" --chrome=floating
if ui_layout_part docked; then
  order "Docked" --chrome=docked
fi
ui_finish 'UI Sheet Walls below Operation'
