#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowPlates.cpp app/files/MainWindowPrint.cpp app/print/OwnSettingsDialog.cpp
# check-all sources: app/print/NozzleAssignments.cpp app/print/NozzlePlatesDialog.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/print_nozzles.rs core/model/src/document/print_nozzles.rs
# check-all sources: core/model/src/document/print_import.rs core/model/src/print_files core/model-leaves/src/print_files core/model-api/src/print_plates.rs
# check-all sources: tools/ui-scripts/plate-nozzles tools/ui-scripts/plate-nozzles.mitcad-ui tools/cli
# Nozzle assignments per plate (mitcad#6676), the shared input script
# tools/ui-scripts/plate-nozzles.mitcad-ui (also run by
# tools/ui-windows-plate-nozzles-test.ps1 and
# tools/ui-macos-plate-nozzles-test.sh): Import from Slicer of a project whose
# plates assign nozzles differently asks for the plate; the assignments are
# changed, undone and cleared in Plate Settings, for a design without plates
# and for its second plate; Send to Slicer writes both plates with their own
# (tools/ui-scripts/plate-nozzles-verify.py). Light in the Floating layout,
# dark in the Docked one, with pictures of the dialogs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-plate-nozzles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-plate-nozzles.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/plate-nozzles.mitcad-ui
# The app's temporary folder, where the files for the slicer go.
export TMPDIR=$WORK/tmp
mkdir -p "$TMPDIR" "$XDG_CONFIG_HOME/Mitcad"
# The project and the design, written in the folder of the relative paths.
cp "$here/ui-scripts/plate-nozzles/printer.json" "$WORK/printer.json"
for script in project:source design:nozzles; do
  (cd "$WORK" && "$CLI" run "$here/ui-scripts/plate-nozzles/${script%%:*}.json" --save "$WORK/${script#*:}.mitcad") \
    > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli: ${script%%:*}.json"; exit 1; }
done
[ -s "$WORK/project.3mf" ] || { ui_fail "no project.3mf"; exit 1; }
ui_start_display
for run in light:floating dark:docked; do
  ui_layout_part "$run" || continue
  scheme=${run%%:*}
  chrome=${run#*:}
  # A slicer that does nothing: the 3MF stays where it was written.
  printf '[print]\nslicerName=Fixture slicer\nslicerProgram=%s\nformat=3mf\nreuseWindow=false\n' \
    "$(command -v true)" > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  export MITCAD_TEST_COLOR_SCHEME=$scheme
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$WORK/nozzles.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "nozzle assignments driver timed out ($scheme)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "nozzles imported, changed, undone, cleared and sent ($scheme, $chrome)"
  python3 -I "$here/ui-scripts/plate-nozzles-verify.py" "$TMPDIR/mitcad-print/nozzles/nozzles.3mf" ||
    ui_fail "the 3MF of the plates ($scheme)"
  for picture in import print plate; do
    [ -s "$WORK/plate-nozzles-$picture-$scheme.png" ] || ui_fail "no picture of $picture ($scheme)"
    # The pictures for the ticket, kept beside the test's log.
    cp "$WORK/plate-nozzles-$picture-$scheme.png" "$ROOT/build/plate-nozzles-$picture-$chrome-$scheme.png" 2> /dev/null
  done
done
ui_finish 'UI nozzle assignments per plate'
