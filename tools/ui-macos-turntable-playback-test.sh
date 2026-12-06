#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/LiveTurntableView.cpp app/MainWindowJoints.cpp app/MainWindowMotion.cpp
# check-all sources: app/MainWindowExplode.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/turntable-playback.mitcad-ui tools/ui-scripts/turntable-playback.json
# View › Turntable while an assembly plays (mitcad#3568, GitHub
# mitcad/Mitcad#1208): the shared input script
# tools/ui-scripts/turntable-playback.mitcad-ui of
# tools/ui-turntable-playback-test.sh in the Qt frontend, in the Floating and
# then the Docked layout, each with settings of its own, on the linkage that
# mitcad-cli makes (tools/ui-scripts/turntable-playback.json).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-turntable-playback-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/turntable-playback.json" --save "$MITCAD_TEST_WORK/turntable-playback.mitcad" || exit 1
for chrome in floating docked; do
  export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-turntable-playback-$chrome
  mkdir -p "$MITCAD_SETTINGS_DIR"
  cp "$MITCAD_TEST_WORK/turntable-playback.mitcad" "$MITCAD_TEST_WORK/run-$chrome.mitcad" || exit 1
  MITCAD_TEST_INPUT=$here/ui-scripts/turntable-playback.mitcad-ui MITCAD_TEST_STEP_MS=50 \
    ui_run_app "turntable-playback-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" \
    --open "$MITCAD_TEST_WORK/run-$chrome.mitcad"
  ui_expect_log '^View turntable: turns on while a playback poses the bodies' "$chrome: the turn went on through a playback"
  ui_expect_log '^TestDriver: done' "$chrome: View › Turntable while an assembly plays, every step of the script"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: no failed assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt turntable-playback'
