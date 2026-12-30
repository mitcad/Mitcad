#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp
# check-all sources: core/model-commands/src/document/parameter_moves.rs core/model-api/src/parameter_moves.rs
# check-all sources: app/framework/TestDriverCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/move-to-user-parameters.mitcad-ui tools/ui-scripts/move-to-user-parameters.json
# Move to User Parameters in Edit Parameters (mitcad#4788, GitHub
# mitcad/Mitcad#1640) through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/move-to-user-parameters.json): the model parameters' ★
# cells say why they have no star, the Form tab's empty text names the User
# Parameters tab, an extrusion's distance and a sketch dimension's named
# parameter each move from their row menus in one undo step, keeping name,
# value and the body, the moved one starred shows on the Form tab, and
# Undo takes each step back. The steps are
# tools/ui-scripts/move-to-user-parameters.mitcad-ui, run in the Floating
# and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-to-user-parameters-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
# The node's own folder in a check: the build tree is on the network there,
# and mitcad-cli flushes the design it saves to disk, so its save, the copy
# and the opening wait whenever the file server stalls (mitcad#7803).
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-move-to-user-parameters.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/move-to-user-parameters.mitcad-ui
"$cli" run "$here/ui-scripts/move-to-user-parameters.json" --save "$work/move.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/move.mitcad" "$work/move-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/move-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "move to user parameters driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Parameters moved to User Parameters: depth' "an extrusion's distance moved ($1)"
  ui_expect_log 'Parameters moved to User Parameters: ring_od' "a sketch dimension's parameter moved ($1)"
  ui_expect_log 'TestDriver: done' "the moves, the star, the Form tab and Undo ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Move to User Parameters'
