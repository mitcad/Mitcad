#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/SelectionPair.cpp core/model-api/src/measure_sketch_picks.rs tools/cli
# The selection card's values between two selected items (mitcad#6968): the
# shared tools/ui-scripts/selection-pair.mitcad-ui in the shared Qt UI, in
# the Floating and the Docked layout, as tools/ui-selection-pair-test.sh
# runs it on Linux (the script's ctrl is Qt's Control modifier, the Cmd key
# on macOS).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-selection-pair-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=140
work=$UI_OUT/files
mkdir -p "$work"
"$cli" run "$here/cli/tests/measure_sketch_picks_6968.json" --save "$work/pairs.mitcad" || exit 1
for chrome in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/selection-pair.mitcad-ui \
    ui_run_app "selection-pair-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$work/pairs.mitcad"
  ui_expect_log '^TestDriver: done' "the card shows what lies between two picks, as Measure does ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt selection card between two picks'
