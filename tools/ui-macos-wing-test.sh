#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingCommand.cpp app/commands/WingSections.cpp app/commands/AirfoilInputs.cpp
# check-all sources: app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/wing.rs core/model/src/features/wing/panel.rs
# check-all sources: tools/ui-scripts/wing.mitcad-ui
# Wing (mitcad#6185) in the macOS VM, as tools/ui-wing-test.sh does on Linux:
# the shared steps tools/ui-scripts/wing.mitcad-ui in an empty design, in the
# Floating and the Docked layout.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-wing-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=60
for chrome in floating docked; do
  mkdir -p "$UI_OUT/files-$chrome"
  MITCAD_TEST_WORK=$UI_OUT/files-$chrome MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/wing.mitcad-ui \
    ui_run_app "wing-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome"
  ui_expect_log '^TestDriver: done' \
    "a wing previewed, canceled, made from parameters, edited and followed by its root chord ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed wing assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: wing'
