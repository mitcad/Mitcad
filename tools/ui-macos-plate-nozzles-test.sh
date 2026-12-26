#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowPlates.cpp app/files/MainWindowPrint.cpp app/print/OwnSettingsDialog.cpp
# check-all sources: app/print/NozzleAssignments.cpp app/print/NozzlePlatesDialog.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/print_nozzles.rs core/model/src/document/print_nozzles.rs
# check-all sources: core/model/src/document/print_import.rs core/model/src/print_files core/model-leaves/src/print_files core/model-api/src/print_plates.rs
# check-all sources: tools/ui-scripts/plate-nozzles tools/ui-scripts/plate-nozzles.mitcad-ui tools/cli
# Nozzle assignments per plate (mitcad#6676) on macOS in Qt, light and dark,
# the shared input script tools/ui-scripts/plate-nozzles.mitcad-ui as
# tools/ui-plate-nozzles-test.sh runs it on Linux: Import from Slicer of a
# project whose plates assign nozzles differently asks for the plate; the
# assignments are changed, undone and cleared in Plate Settings; Send to
# Slicer (a fixture slicer that does nothing) writes two plates with their own.
# Usage: tools/ui-macos-plate-nozzles-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
cli=$2
ui_init "$1" "$3"
UI_TIMEOUT=300
# QDir::tempPath and the exported files belong to this evidence directory.
export TMPDIR=$UI_OUT/tmp
mkdir -p "$TMPDIR"
for scheme in light dark; do
  rm -rf "$MITCAD_SETTINGS_DIR"
  # QSettings uses the macOS organization domain even with IniFormat.
  mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
  printf '[print]\nslicerName=Fixture slicer\nslicerProgram=/usr/bin/true\nformat=3mf\nreuseWindow=false\n' \
    > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
  export MITCAD_TEST_WORK=$UI_OUT/files/$scheme
  rm -rf "$MITCAD_TEST_WORK"
  mkdir -p "$MITCAD_TEST_WORK"
  # The project and the design, written in the folder of the relative paths.
  cp "$here/ui-scripts/plate-nozzles/printer.json" "$MITCAD_TEST_WORK/printer.json"
  for script in project:source design:nozzles; do
    (cd "$MITCAD_TEST_WORK" && "$cli" run "$here/ui-scripts/plate-nozzles/${script%%:*}.json" \
      --save "$MITCAD_TEST_WORK/${script#*:}.mitcad") > "$UI_OUT/setup-$scheme.log" 2>&1 ||
      { cat "$UI_OUT/setup-$scheme.log" >&2; exit 1; }
  done
  MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_STEP_MS=90 MITCAD_TEST_INPUT=$here/ui-scripts/plate-nozzles.mitcad-ui \
    ui_run_app "plate-nozzles-$scheme" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
      --open "$MITCAD_TEST_WORK/nozzles.mitcad"
  ui_expect_log '^TestDriver: done' "$scheme: nozzles imported, changed, undone, cleared and sent"
  for problem in '^TestDriver: FAIL' 'Unable to simultaneously satisfy constraints' 'OCCT view event failed:'; do
    ui_expect_no_log "$problem" "$scheme: no $problem"
  done
  if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi
  python3 -I "$here/ui-scripts/plate-nozzles-verify.py" "$TMPDIR/mitcad-print/nozzles/nozzles.3mf" || exit 1
  for picture in import print plate; do
    [ -s "$MITCAD_TEST_WORK/plate-nozzles-$picture-$scheme.png" ] ||
      { echo "FAIL: $scheme: no picture of $picture" >&2; exit 1; }
  done
done
echo 'PASS: nozzle assignments per plate in Qt on macOS, light and dark'
