#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/F3dImport.cpp app/files/FileDialogs.cpp app/files/FileFormats.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/files/MissingFilesDialog.cpp app/files/MainWindowMissingFiles.cpp
# check-all sources: core/ffi-imports/src/sldprt_import.rs core/ffi-imports/src/iam_import.rs core/sldprt core/xt tools/cli
# check-all sources: tools/ui-scripts/sldprt-open-locate.mitcad-ui tools/ui-scripts/sldprt-missing-files.mitcad-ui
# check-all sources: tools/ui-scripts/sldprt-part-history.mitcad-ui
# check-all sources: core/ffi-imports/src/guarded_import.rs core/ffi-kernel/src/guard_reading.rs
# check-all sources: core/import-base/src/whole_import.rs core/import-base/src/file_search.rs
# The .sldprt and .sldasm import through the real UI (mitcad#2929), on the
# reader's test files (mitcad-cli import-sldprt --write-test: Block.SLDPRT,
# Pin.sldprt, Imported.sldprt, Sub.SLDASM and Top.SLDASM, whose part
# Gone.sldprt is not there), a copy of Pin.sldprt renamed out of them
# (moved/renamed/Spare.sldprt) and one of Block.SLDPRT under the missing
# part's name (moved/library/Gone.sldprt), in the shared input scripts
# tools/ui-scripts/sldprt-*.mitcad-ui:
#   1. --open of Top.SLDASM asks nothing: the four part files and the
#      sub-assembly come in, Gone.sldprt as an empty component; Locate
#      Missing File... of its Browser row is refused while the memory is
#      low (mitcad#6464), then fills it from Spare.sldprt;
#   2. File > Import of Top.SLDASM: the Missing Files dialog lists
#      Gone.sldprt; Search Folder... of moved/ finds it by name; Import
#      brings every part in;
#   3. --open of Block.SLDPRT, which keeps no feature tree: the Import
#      Report's summary says why its feature history was not read, and
#      its Warnings section has the reason (mitcad#4551).
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs.
# Usage: tools/ui-sldprt-import-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sldprt-import.XXXXXX") || exit 2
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

{ "$CLI" import-sldprt --write-test "$work/files" &&
  mkdir -p "$work/moved/renamed" "$work/moved/library" &&
  cp "$work/files/Pin.sldprt" "$work/moved/renamed/Spare.sldprt" &&
  cp "$work/files/Block.SLDPRT" "$work/moved/library/Gone.sldprt"; } \
  > "$work/write.log" 2>&1 || { cat "$work/write.log"; ui_fail "mitcad-cli: the test files"; exit 1; }
ui_start_display

MITCAD_TEST_INPUT=$here/ui-scripts/sldprt-open-locate.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/files/Top.SLDASM"
wait_driver 'open and Locate Missing File'
ui_expect_log 'TestDriver: done' 'the assembly opened, its missing part filled from Spare.sldprt'
grep -E '^(Import report: |Locate Missing File of )' "$UI_LOG" | sed 's/^/     /'

MITCAD_TEST_INPUT=$here/ui-scripts/sldprt-missing-files.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
wait_driver 'the Missing Files dialog'
ui_expect_log 'TestDriver: done' 'Search Folder and Import of the Missing Files dialog'
grep -E '^Missing Files' "$UI_LOG" | sed 's/^/     /'

MITCAD_TEST_INPUT=$here/ui-scripts/sldprt-part-history.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/files/Block.SLDPRT"
wait_driver 'the part feature history in the Import Report'
ui_expect_log 'TestDriver: done' 'the part Import Report says why its feature history was not read'
grep -E '^Import report (summary|warnings): Block' "$UI_LOG" | sed 's/^/     /'
ui_finish 'UI .sldprt and .sldasm import'
