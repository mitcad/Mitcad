#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingCommand.cpp app/commands/WingSections.cpp app/commands/AirfoilInputs.cpp
# check-all sources: app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/wing.rs core/model/src/features/wing/panel.rs
# check-all sources: tools/ui-scripts/wing.mitcad-ui
# Wing (mitcad#6185) in the Floating and the Docked layout: its preview on
# XY canceled without a trace, the user guide's panel on XZ from user
# parameters (volume and center of mass), edited with its values back, a
# span of 0 refused in words, a tip profile of its own, a changed root
# chord, Undo and Redo. The shared steps are tools/ui-scripts/wing.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-wing.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/wing.mitcad-ui
ui_start_display

# wing NAME [app arguments]: the script's steps in one layout.
wing() {
  local name=$1
  shift
  echo "=== Wing, $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --no-recovery "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the wing driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Wing|wing' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: a wing previewed, canceled, made from parameters, edited and followed by its root chord"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  wing "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  wing "Docked" --chrome=docked
fi
ui_finish 'UI wing'
