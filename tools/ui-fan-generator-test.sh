#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FanCommand.cpp app/commands/BladeInputs.cpp app/commands/AirfoilInputs.cpp app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/fan.rs core/model/src/features/fan core/model/src/features/propeller core/model-api/src/fans.rs
# check-all sources: app/simulate/MainWindowSimulateFan.cpp app/simulate/RotorPanels.cpp app/simulate/FlowStudyPanels.cpp app/simulate/FlowStudy.cpp
# check-all sources: core/model/src/simulation/fan.rs core/model/src/document/simulation_fan.rs core/model-api/src/simulation_fan.rs
# check-all sources: tools/ui-scripts/fan-generator.mitcad-ui
# Fan (mitcad#8138) in the Floating and the Docked layout: its preview on XY
# with its directions, canceled without a trace; an axial fan whose typed
# values stay over a change of size, or wait for one with room for them; its
# study on the Simulate workspace's Fan tab, solved, with its results; a ducted
# fan and a blower; the axial fan edited, a bore wider than the hub
# refused in words, Undo and Redo. The steps are
# tools/ui-scripts/fan-generator.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fan-generator-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-fan-generator.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/fan-generator.mitcad-ui
ui_start_display

# fan NAME [app arguments]: the script's steps in one layout.
fan() {
  local name=$1
  shift
  echo "=== Fan, $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  # Each layout solves the study itself.
  export MITCAD_SIMULATION_CACHE=$MITCAD_TEST_WORK/simulation-cache
  ui_start_app --ui=qt --no-mcp --no-recovery "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the fan driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Fan|fan' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: a fan previewed, canceled, studied, one of each type made, one edited, undone and redone"
}

fan "Floating" --chrome=floating
if ui_layout_part docked; then
  fan "Docked" --chrome=docked
fi
ui_finish 'UI fan generator'
