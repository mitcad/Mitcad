#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AirfoilFamilies.cpp app/commands/AirfoilInputs.cpp
# check-all sources: app/commands/SketchAirfoilCommands.cpp app/commands/WingCommand.cpp
# check-all sources: core/sketch/src/airfoil/family.rs core/sketch/src/airfoil/preset.rs core/sketch/src/airfoil/designation.rs
# check-all sources: core/model-api/src/airfoil_profile.rs tools/ui-scripts/airfoil-families.mitcad-ui
# The NACA families in the airfoil rows (mitcad#6187) in the Floating and the
# Docked layout: a sketch's airfoil made a 6-series and a five-digit one by
# its Profile Type and its designation, the formulas left out and kept named
# and replaced, Undo and Redo; a wing whose ends are of two families, opened
# again, refused and changed. The shared steps are
# tools/ui-scripts/airfoil-families.mitcad-ui; the Windows twin is
# tools/ui-windows-airfoil-families-test.ps1, the macOS one
# tools/ui-macos-airfoil-families-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-airfoil-families-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/airfoil-families.mitcad-ui
ui_start_display

# families NAME [app arguments]: the script's steps in one layout.
families() {
  local name=$1
  shift
  echo "=== Airfoil families, $name"
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the airfoil families driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Airfoil|Wing' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: an airfoil and a wing of other families, changed, refused and undone"
}

families "Floating" --chrome=floating
if ui_layout_part docked; then
  families "Docked" --chrome=docked
fi
ui_finish 'UI airfoil families'
