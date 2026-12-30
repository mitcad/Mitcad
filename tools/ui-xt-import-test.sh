#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/F3dImport.cpp app/files/FileDialogs.cpp app/files/FileFormats.cpp
# check-all sources: app/files/MainWindowFiles.cpp core/ffi-imports/src/xt_import.rs core/ffi-imports/src/sldprt_import.rs
# check-all sources: core/xt tools/cli tools/ui-scripts/xt-open-text.mitcad-ui
# check-all sources: tools/ui-scripts/xt-import-assembly.mitcad-ui
# The XT import through the real UI (mitcad#5979), on the import's test
# files (mitcad-cli import-xt --write-test), in the shared input scripts
# tools/ui-scripts/xt-*.mitcad-ui:
#   1. --open of Cube.x_t (the text form): a new design of the cube, one
#      valid body; the Import Report names the text form;
#   2. File > Import of Frame.x_b (neutral binary, an assembly of two
#      instances of one cube) into the empty design: one component, two
#      occurrences, its body valid.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs.
# Usage: tools/ui-xt-import-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-xt-import.XXXXXX") || exit 2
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

"$CLI" import-xt --write-test "$work/files" > "$work/write.log" 2>&1 ||
  { cat "$work/write.log"; ui_fail "mitcad-cli: the test files"; exit 1; }
ui_start_display

MITCAD_TEST_INPUT=$here/ui-scripts/xt-open-text.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/files/Cube.x_t"
wait_driver 'File > Open of an .x_t file'
ui_expect_log 'TestDriver: done' 'the text-form cube opened as a new design'
grep -E '^Import report( summary)?: ' "$UI_LOG" | sed 's/^/     /'

MITCAD_TEST_INPUT=$here/ui-scripts/xt-import-assembly.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
wait_driver 'File > Import of an .x_b assembly'
ui_expect_log 'TestDriver: done' 'the binary assembly imported: one component, two occurrences'
grep -E '^Import report( summary)?: ' "$UI_LOG" | sed 's/^/     /'
ui_finish 'UI XT import'
