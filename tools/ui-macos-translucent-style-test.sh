#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp tools/cli
# check-all sources: app/PickContext.cpp app/PickContext.hpp
# check-all sources: tools/ui-scripts/translucent-style.mitcad-ui tools/ui-scripts/translucent-style.json
# View › Visual Style › Translucent (mitcad#3256) in the shared Qt UI on
# macOS, in the Floating and the Docked layout: the shared input script
# tools/ui-scripts/translucent-style.mitcad-ui of
# tools/ui-translucent-style-test.sh, whose menu step chooses the style in
# the AppKit menu bar here.
# Usage: tools/ui-macos-translucent-style-test.sh <app> <cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-translucent-style-test.sh <app> <cli> <output directory>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/translucent-style.json" --save "$MITCAD_TEST_WORK/translucent.mitcad" || exit 1

for layout in floating docked; do
  echo "--- $layout: View › Visual Style › Translucent"
  MITCAD_TEST_INPUT=$here/ui-scripts/translucent-style.mitcad-ui \
    ui_run_app "translucent-style-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/translucent.mitcad"
  ui_expect_log '^Visual style Translucent$' "$layout: Translucent from the menu bar"
  ui_expect_log '^View translucent: 5 bodies at 80%$' "$layout: the five shown bodies drawn translucent"
  ui_expect_log '^View translucent: none$' "$layout: the previous style back"
  ui_expect_log '^TestDriver: done' "$layout: every step of the script"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed step"
  [ "$UI_FAILURES" = 0 ] || exit 1
done

echo 'PASS: Qt: View › Visual Style › Translucent (mitcad#3256)'
