#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingStructureCommand.cpp app/commands/WingStructureInputs.cpp app/commands/WingStructureDefinition.cpp
# check-all sources: app/framework/EditedRows.cpp core/model/src/features/wing_structure.rs core/model-api/src/wing_structures.rs
# check-all sources: tools/ui-scripts/wing-structure.mitcad-ui tools/ui-scripts/wing-structure-edit.mitcad-ui
# A wing's ribs and spars (mitcad#7196) in the macOS VM, as
# tools/ui-wing-structure-test.sh does on Linux: the shared steps
# tools/ui-scripts/wing-structure.mitcad-ui in the Floating layout and
# wing-structure-edit.mitcad-ui in the Docked one, each in an empty design.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-wing-structure-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=60
for chrome in floating docked; do
  script=wing-structure.mitcad-ui
  [ "$chrome" = floating ] || script=wing-structure-edit.mitcad-ui
  mkdir -p "$UI_OUT/files-$chrome"
  MITCAD_TEST_WORK=$UI_OUT/files-$chrome MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    ui_run_app "wing-structure-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome"
  ui_expect_log '^TestDriver: done' "a wing's ribs and spars built or edited in its panel ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed wing structure assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: wing structure'
