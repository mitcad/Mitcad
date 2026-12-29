#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AirfoilInputs.cpp app/commands/SketchAirfoilCommands.cpp app/commands/WingCommand.cpp
# check-all sources: core/sketch/src/airfoil/file_section.rs core/sketch/src/airfoil/file_fit.rs core/model-api/src/airfoil_profile.rs
# check-all sources: tools/ui-scripts/airfoil-file.mitcad-ui tools/ui-fixtures/airfoil-file
# Airfoils from files (mitcad#6186) in the macOS VM, as
# tools/ui-airfoil-file-test.sh does on Linux: the shared steps
# tools/ui-scripts/airfoil-file.mitcad-ui on the made-up sections of
# tools/ui-fixtures/airfoil-file, in the Floating and the Docked layout.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-airfoil-file-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=60
for chrome in floating docked; do
  files=$UI_OUT/files-$chrome
  export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-$chrome
  mkdir -p "$files" "$MITCAD_SETTINGS_DIR/mitcad.org" || exit 1
  cp "$here"/ui-fixtures/airfoil-file/*.dat "$files/" || exit 1
  # Open the file dialog in the fixture folder, away from the user's Documents.
  printf '[fileDialogs]\nimport=%s\n' "$files" > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini" || exit 1
  MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=50 \
    MITCAD_TEST_INPUT=$here/ui-scripts/airfoil-file.mitcad-ui \
    ui_run_app "airfoil-file-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome"
  ui_expect_log '^TestDriver: done' \
    "an airfoil and a wing of a file, edited, replaced and refused ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: airfoil file'
