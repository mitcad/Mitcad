#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/ViewTessellation.hpp app/framework/DisplayMeshes.cpp
# check-all sources: geometry/io/src/mesh.cpp geometry/io/src/step.cpp geometry/tests/letter_ring.hpp
# check-all sources: core/tests/test_exchange.cpp tools/ui-scripts/letter-opening.mitcad-ui
# The opening of a raised letter "o" imported from a STEP file shows what is
# behind it (mitcad#7291) on macOS in Qt, as tools/ui-letter-opening-test.sh
# on Linux: the shared input script tools/ui-scripts/letter-opening.mitcad-ui
# on letter.step of test_exchange --write-letter, shaded and with the
# letter's face selected at three zoom levels, Floating and Docked.
# Usage: tools/ui-macos-letter-opening-test.sh <app> <test_exchange> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-letter-opening-test.sh <app> <test_exchange> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$2" --write-letter "$MITCAD_TEST_WORK/letter.step" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log" >&2; echo 'FAIL: test_exchange: the letter' >&2; exit 1; }
for chrome in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/letter-opening.mitcad-ui \
    ui_run_app "letter-opening-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$MITCAD_TEST_WORK/letter.step"
  ui_expect_log '^TestDriver: done' "both halves of the letter's opening show the plate behind it ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed step ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: opening of an imported letter'
