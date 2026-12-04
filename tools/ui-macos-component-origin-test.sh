#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowOrigin.cpp app/MainWindowActivate.cpp app/OcctViewer.cpp
# check-all sources: app/browser/ComponentOrigin.cpp app/browser/BrowserPanel.cpp app/browser/ActivateQuestion.cpp
# check-all sources: app/framework/CommandSession.cpp app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/component-origin.mitcad-ui tools/ui-scripts/component-origin.json
# The active component's origin (mitcad#3322) in the Qt frontend on macOS,
# as tools/ui-component-origin-test.sh on Linux: the shared steps
# tools/ui-scripts/component-origin.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/component-origin.json: A:1 turned 45 degrees about
# Z and moved 4 mm up, A active), in the Floating and the Docked layout:
# Create Sketch draws A's origin where A:1 places it, the root's pale, and
# a click on XZ gives a sketch in the plane drawn, the view along its
# normal; Offset Plane on that XZ lies where its preview drew it; with Root
# active the design's origin as before; A:1's own Origin folder in the
# Browser picks A's XZ.
# Usage: tools/ui-macos-component-origin-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-component-origin-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/component-origin.json" --save "$MITCAD_TEST_WORK/component-origin.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run component-origin.json' >&2; exit 1; }
for layout in floating docked; do
  design=$MITCAD_TEST_WORK/component-origin-$layout.mitcad
  cp "$MITCAD_TEST_WORK/component-origin.mitcad" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/component-origin.mitcad-ui MITCAD_TEST_STEP_MS=50 MITCAD_LOG_PICKS=1 \
    ui_run_app "component-origin-$layout" --ui=qt --no-recovery --no-mcp --no-native-dialogs "--chrome=$layout" \
    --open "$design"
  ui_expect_log "^Origin drawn: A's at O1, the root's pale" "A's origin drawn at A:1, the root's pale ($layout)"
  ui_expect_log '^Sketch frame in the design [(]at O1[)]: origin [(]0[.]000000, 0[.]000000, 4[.]000000[)], normal [(]0[.]707107, -0[.]707107, 0[.]000000[)]' \
    "the sketch lies in the XZ plane drawn for A ($layout)"
  ui_expect_log 'in the design: origin [(]-7[.]07107, 7[.]07107, 4[)], normal [(]-0[.]707107, 0[.]707107, 0[)]$' \
    "the offset plane where its preview was, 10 mm from A's XZ ($layout)"
  ui_expect_log '^Sketch frame in the design: origin [(]0[.]000000, 0[.]000000, 0[.]000000[)], normal [(]0[.]000000, -?1[.]000000, 0[.]000000[)]' \
    "with Root active a sketch on the design's XZ ($layout)"
  ui_expect_log '^TestDriver: done' "the active component's origin drawn and picked where it is ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed component origin assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt component origin'
