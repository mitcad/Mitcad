#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/framework/InputTurn.hpp app/framework/DocumentSession.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/dwg core/ffi-imports/src/dwg_import.rs tools/cli tools/ui-scripts/import-busy.mitcad-ui
# An import that finishes while a job holds the model (mitcad#6319) through
# the real UI, the shared input script tools/ui-scripts/import-busy.mitcad-ui
# (also run by tools/ui-windows-import-busy-test.ps1) on the DWG reader's
# test drawing that mitcad-cli writes: the import process ends while a job
# of the test's own runs, the design waits for the job, and then opens once,
# from the results the process handed over, without an error.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-import-busy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-import-busy.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" import-dwg --write-test "$work/truss.dwg" --version R2018 > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'cannot write the test drawing'; exit 1; }
export MITCAD_BUSY_DWG=$work/truss.dwg
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/import-busy.mitcad-ui
# Each item of the drawing takes this much longer in the import process, so
# that the job has the model before it ends.
export MITCAD_TEST_RECOMPUTE_DELAY_MS=import_dwg=500
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'import while busy driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Import of truss.dwg waits until the model is idle' 'the finished import waits for the job'
ui_expect_log 'Import of truss.dwg goes on: the model is idle' 'the import goes on after the job'
opened=$(grep -c '^Imported truss[.]dwg: 6 bodies' "$UI_LOG")
[ "$opened" = 1 ] || { ui_fail "the design opened $opened times"; exit 1; }
echo 'ok   the design opened once'
# What the import process handed over is still there after the wait.
handed=$(sed -n 's/^Import handed over \([0-9]*\) results$/\1/p' "$UI_LOG" | tail -1)
[ "${handed:-0}" -gt 0 ] || { ui_fail 'the import process handed over no results'; exit 1; }
grep -Eq '^Results handed over for truss[.]dwg: restored [1-9]' "$UI_LOG" ||
  { ui_fail "none of the $handed results handed over was there after the wait"; exit 1; }
echo "ok   the results handed over ($handed) lasted through the wait"
ui_expect_log 'TestDriver: done' 'an import that finished while a job held the model'
ui_finish 'UI import that finishes while a job holds the model'
