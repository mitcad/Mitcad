#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ShaftGrooveCommands.cpp core/model/src/features/shaft_groove.rs core/model-leaves/src/features/shaft_groove app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-leaves/data/shaft_grooves.json core/model-api/src/shaft_grooves.rs
# check-all sources: tools/ui-scripts/shaft-groove.mitcad-ui tools/ui-scripts/shaft-groove.json
# Shaft Groove (mitcad#6397): the shared input script
# tools/ui-scripts/shaft-groove.mitcad-ui of tools/ui-shaft-groove-test.sh in
# the Qt frontend, in the Floating and the Docked layout.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-shaft-groove-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180

# run <chrome>: the shared steps on a design of its own in that layout.
run() {
  local work=$UI_OUT/files-$1
  echo "--- $1"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/shaft-groove.json" --save "$work/shaft-groove.mitcad" || exit 1
  MITCAD_TEST_WORK=$work MITCAD_TEST_INPUT=$here/ui-scripts/shaft-groove.mitcad-ui \
    ui_run_app "shaft-groove-$1" --ui=qt --no-recovery --no-mcp --chrome="$1" --open "$work/shaft-groove.mitcad"
  ui_expect_log 'Added shaft groove \(DIN 471, size 25\)' "the ring's groove was added ($1)"
  ui_expect_log 'Added shaft groove \(DIN 6885-1, size 8\)' "the keyway was added ($1)"
  ui_expect_log '^TestDriver: done' "Shaft Groove (mitcad#6397): every step of the script ($1)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed step ($1)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Shaft Groove (mitcad#6397)'
