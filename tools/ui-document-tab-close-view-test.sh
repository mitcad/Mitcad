#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewGlState.hpp
# check-all sources: app/DocumentFrame.cpp app/WindowManager.cpp app/framework/TestDriverDocuments.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: tools/ui-scripts/document-tab-close-view.mitcad-ui tools/cli
# Closing a design's tab leaves the other designs' 3D views drawn
# (mitcad#5171): six designs as tabs in one window, closed one after
# another with a tab's ×, a middle click, the tab menu's Close and File ›
# Close, by the shared input script tools/ui-scripts/document-tab-close-view.mitcad-ui.
# After each close the view that goes says it let go of its OpenGL
# resources in its own context, the shown view's first frame after it
# reads a state it can draw with, and its picture is the one from before;
# a state counted as broken (MITCAD_TEST_GL_OTHER_VIEW_GONE) rebuilds the
# view as after a graphics driver reset. The app quits with status 0 and
# writes no crash report.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-document-tab-close-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-document-tab-close-view.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100

export MITCAD_TEST_WORK=$work/run
mkdir -p "$MITCAD_TEST_WORK/crashes"
# Six boxes of their own sizes, so that each view shows another picture.
size=10
for name in first second third fourth fifth sixth; do
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0], "length": %s, "width": %s, "height": %s, "operation": "new_body"}}]\n' \
    "$size" "$((size + 5))" "$((size * 2))" > "$work/$name.json"
  "$cli" run "$work/$name.json" --save "$MITCAD_TEST_WORK/$name.mitcad" > "$work/cli-$name.log" 2>&1 ||
    { cat "$work/cli-$name.log"; ui_fail "mitcad-cli could not make $name"; exit 1; }
  size=$((size + 4))
done
export MITCAD_CRASH_DIR=$MITCAD_TEST_WORK/crashes
export MITCAD_TEST_INPUT=$here/ui-scripts/document-tab-close-view.mitcad-ui
unset MITCAD_TEST_GL_OTHER_VIEW_GONE MITCAD_TEST_GL_RESET MITCAD_TEST_GL_FAILURE

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$MITCAD_TEST_WORK/first.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; cat "$UI_LOG"; exit 1; }
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail 'a step failed'
  exit 1
fi
grep -Eq '^TestDriver: quit' "$UI_LOG" || { ui_fail 'the script did not reach its quit'; exit 1; }
[ "$status" = 0 ] || { ui_fail "the app did not quit cleanly (status $status)"; exit 1; }
if compgen -G "$MITCAD_CRASH_DIR/*.crash" > /dev/null; then
  ls -l "$MITCAD_CRASH_DIR"
  ui_fail 'a crash report was written'
  exit 1
fi
closed=$(grep -c 'its OpenGL resources let go in its own context$' "$UI_LOG")
[ "$closed" -ge 5 ] || { ui_fail "only $closed of the five closed views let go in their own context"; exit 1; }
echo 'ok   five tabs closed (×, middle click, tab menu, File › Close): the remaining views drew the same pictures'
echo 'ok   a state counted as broken rebuilt the view, told in words, the same picture'
ui_finish 'UI closing a design tab keeps the other 3D views'
