#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingCommand.cpp app/commands/WingSections.cpp app/framework/EditedRows.cpp
# check-all sources: core/model/src/features/wing.rs core/model-api/src/wings.rs
# check-all sources: tools/ui-scripts/wing-sections.mitcad-ui tools/ui-scripts/wing-sections-edit.mitcad-ui
# A wing of several sections (mitcad#7196) in the macOS VM, as
# tools/ui-wing-sections-test.sh does on Linux: the shared steps
# tools/ui-scripts/wing-sections.mitcad-ui in the Floating layout and
# wing-sections-edit.mitcad-ui in the Docked one, each in an empty design.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-wing-sections-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=60
for chrome in floating docked; do
  script=wing-sections.mitcad-ui
  [ "$chrome" = floating ] || script=wing-sections-edit.mitcad-ui
  mkdir -p "$UI_OUT/files-$chrome"
  MITCAD_TEST_WORK=$UI_OUT/files-$chrome MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    ui_run_app "wing-sections-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome"
  ui_expect_log '^TestDriver: done' "a wing of several sections built or edited in its panel ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed wing sections assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: wing sections'
