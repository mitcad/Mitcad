#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PrimitiveCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/primitive.rs geometry/src/primitive.cpp
# check-all sources: tools/ui-scripts/primitive-tube.mitcad-ui
# Tube (mitcad#5761) in the macOS VM, as tools/ui-primitive-tube-test.sh
# does on Linux: the shared steps tools/ui-scripts/primitive-tube.mitcad-ui
# in an empty design (a tube from the Create group on XY, edited; volumes,
# faces and the refusal of a bad Inner Diameter checked).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-primitive-tube-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=120
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
MITCAD_TEST_INPUT=$here/ui-scripts/primitive-tube.mitcad-ui MITCAD_TEST_STEP_MS=100 MITCAD_LOG_VOLUMES=1 \
  ui_run_app primitive-tube --ui=qt --no-recovery --no-mcp
ui_expect_log '^TestDriver: done' 'a tube from the Create group placed on XY and edited, its volumes, faces and refusal'
ui_expect_no_log 'TestDriver: FAIL' 'no failed primitive tube assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: primitive tube'
