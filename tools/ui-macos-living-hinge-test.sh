#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/LivingHingeCommand.cpp app/commands/ModifyCommands.cpp core/model/src/features/living_hinge.rs core/model-leaves/src/features/living_hinge app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/living-hinge.mitcad-ui tools/ui-scripts/living-hinge.json
# Living Hinge (mitcad#7214): the shared input script
# tools/ui-scripts/living-hinge.mitcad-ui of tools/ui-living-hinge-test.sh in
# the Qt frontend. A rectangle sketched across a plate, Living Hinge on it,
# each Edge Slits choice, a refused Row Pitch, the hinge edited from the
# timeline and undone, with the volumes the script works out.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-living-hinge-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/living-hinge.json" --save "$MITCAD_TEST_WORK/living-hinge.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/living-hinge.mitcad-ui \
  ui_run_app living-hinge --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/living-hinge.mitcad"
ui_expect_log 'Preview Living Hinge: ok, remark: 60 slits [(]rows: 20,' 'the slits counted in the message'
ui_expect_log 'Added living hinge [(]edge slits: run out[)] in 1 profile' 'the hinge was added'
ui_expect_log '^TestDriver: done' 'Living Hinge (mitcad#7214): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Living Hinge (mitcad#7214)'
