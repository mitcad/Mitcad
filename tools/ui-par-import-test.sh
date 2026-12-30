#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/F3dImport.cpp app/files/FileDialogs.cpp app/files/FileFormats.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/files/MissingFilesDialog.cpp app/files/MainWindowMissingFiles.cpp
# check-all sources: core/ffi-imports/src/par_import.rs core/ffi-imports/src/iam_import.rs core/import-base/src/report_status.rs core/par core/xt tools/cli
# check-all sources: tools/ui-scripts/par-open-locate.mitcad-ui tools/ui-scripts/par-missing-files.mitcad-ui
# The .par, .psm and .asm import through the real UI (mitcad#6766), on the
# import's test files (mitcad-cli import-par --write-test: Block.par,
# Folded.psm, Units/Unit.asm with Units/Plate.par, and Top.asm, whose
# component Gone.par is not there), a copy of Block.par renamed out of them
# (moved/renamed/Spare.par) and one under the missing file's name
# (moved/library/Gone.par), in the shared input scripts
# tools/ui-scripts/par-*.mitcad-ui:
#   1. --open of Top.asm asks nothing: the files that are there come in,
#      Gone.par as an empty component; Locate Missing File... of its
#      Browser row fills it from Spare.par;
#   2. File > Import of Top.asm: the Missing Files dialog lists Gone.par;
#      Search Folder... of moved/ finds it by name; Import brings every
#      component in; then File > Import of Folded.psm into this design.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs.
# Usage: tools/ui-par-import-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-par-import.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work

# wait_driver what: waits for the driver's run of the application to end.
wait_driver() {
  for _ in $(seq 1 2000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
}

{ "$CLI" import-par --write-test "$work/files" &&
  mkdir -p "$work/moved/renamed" "$work/moved/library" &&
  cp "$work/files/Block.par" "$work/moved/renamed/Spare.par" &&
  cp "$work/files/Block.par" "$work/moved/library/Gone.par"; } \
  > "$work/write.log" 2>&1 || { cat "$work/write.log"; ui_fail "mitcad-cli: the test files"; exit 1; }
ui_start_display

MITCAD_TEST_INPUT=$here/ui-scripts/par-open-locate.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/files/Top.asm"
wait_driver 'open and Locate Missing File'
ui_expect_log 'TestDriver: done' 'the assembly opened, its missing component filled from Spare.par'
grep -E '^(Import report: |Locate Missing File of )' "$UI_LOG" | sed 's/^/     /'

MITCAD_TEST_INPUT=$here/ui-scripts/par-missing-files.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
wait_driver 'the Missing Files dialog'
ui_expect_log 'TestDriver: done' 'the missing file found by Search Folder, and a .psm file into the design'
grep -E '^Missing Files' "$UI_LOG" | sed 's/^/     /'

ui_finish 'UI .par, .psm and .asm import'
