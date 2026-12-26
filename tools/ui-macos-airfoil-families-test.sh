#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AirfoilFamilies.cpp app/commands/AirfoilInputs.cpp
# check-all sources: app/commands/SketchAirfoilCommands.cpp app/commands/WingCommand.cpp
# check-all sources: core/sketch/src/airfoil/family.rs core/sketch/src/airfoil/preset.rs core/sketch/src/airfoil/designation.rs
# check-all sources: core/model-api/src/airfoil_profile.rs tools/ui-scripts/airfoil-families.mitcad-ui
# The NACA families in the airfoil rows (mitcad#6187) in the macOS VM, as
# tools/ui-airfoil-families-test.sh does on Linux: the shared steps
# tools/ui-scripts/airfoil-families.mitcad-ui in the Floating and the Docked
# layout.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-airfoil-families-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=60
for chrome in floating docked; do
  MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/airfoil-families.mitcad-ui \
    ui_run_app "airfoil-families-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome"
  ui_expect_log '^TestDriver: done' \
    "an airfoil and a wing of other families, changed, refused and undone ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: airfoil families'
