#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewGlState.hpp
# check-all sources: app/DocumentFrame.cpp app/WindowManager.cpp app/framework/TestDriverDocuments.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: app/framework/DisplayPlatform.cpp app/framework/GraphicsStart.cpp
# check-all sources: tools/ui-scripts/document-tab-close-view.mitcad-ui tools/cli
# check-all sources: app/framework/TestDriverNativeWindows.cpp app/MainWindowStart.cpp
# Closing a design's tab leaves the other designs' 3D views drawn
# (mitcad#5171): six designs as tabs in one window, closed one after
# another with a tab's ×, a middle click, the tab menu's Close and File ›
# Close, a design moved to a new window and dropped back, the last one
# closed to the Start page and opened again, by the shared input script
# tools/ui-scripts/document-tab-close-view.mitcad-ui.
# After each close the view that goes says it let go of its OpenGL
# resources in its own context, the shown view's first frame after it
# reads a state it can draw with, its picture is the one from before, and
# the screen as the X server shows it shows that picture where nothing
# covers the view (expect-screen-shows-view);
# a state counted as broken (MITCAD_TEST_GL_OTHER_VIEW_GONE) rebuilds the
# view as after a graphics driver reset. The app quits with status 0 and
# writes no crash report.
#
# Two runs of the script, one for each way the 3D view draws on X11:
#   egl  Qt's EGL integration (the default), OCCT drawing with Qt's
#        context of the view;
#   glx  X11 with GLX (QT_XCB_GL_INTEGRATION=xcb_glx), where the graphics
#        check starts MitCad again when the EGL integration cannot draw a
#        window (the NVIDIA driver under XWayland, mitcad#2292): each view
#        draws in an EGL context of its own and is read back into the
#        window. The report's "Display platform: xcb (QT_QPA_PLATFORM xcb)"
#        had no "OpenGL through xcb_egl", which only an integration set
#        before the start leaves out: this path is the likelier one there.
#        The run checks that the view drew in its own EGL context and that
#        the start-up line names the integration with its variable.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-document-tab-close-view-test.sh [egl|glx]
#   Without an argument both runs.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
RUNS="egl glx"
case "${1:-}" in
'') ;;
egl | glx) RUNS=$1 ;;
*)
  echo "usage: $0 [egl|glx]" >&2
  exit 2
  ;;
esac
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-document-tab-close-view.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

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
unset QT_XCB_GL_INTEGRATION MITCAD_GRAPHICS_FALLBACK MITCAD_GRAPHICS_RESTARTS MITCAD_GRAPHICS_TRIED

ui_start_display

# run egl|glx: the script once, with its checks.
run() {
  local mode=$1 status closed screens
  echo "--- $mode"
  if [ "$mode" = glx ]; then
    export QT_XCB_GL_INTEGRATION=xcb_glx
  else
    unset QT_XCB_GL_INTEGRATION
  fi
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$MITCAD_TEST_WORK/first.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$mode: the driver timed out"; exit 1; }
  wait "$UI_RUNNER"
  status=$?
  UI_RUNNER=""
  if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
    grep -E '^TestDriver: FAIL' "$UI_LOG"
    ui_fail "$mode: a step failed"
    exit 1
  fi
  grep -Eq '^TestDriver: quit' "$UI_LOG" || { ui_fail "$mode: the script did not reach its quit"; exit 1; }
  [ "$status" = 0 ] || { ui_fail "$mode: the app did not quit cleanly (status $status)"; exit 1; }
  if compgen -G "$MITCAD_CRASH_DIR/*.crash" > /dev/null; then
    ls -l "$MITCAD_CRASH_DIR"
    ui_fail "$mode: a crash report was written"
    exit 1
  fi
  if [ "$mode" = glx ]; then
    grep -q "3D view: drawn in its own EGL context and read back into the window" "$UI_LOG" ||
      { ui_fail "glx: the view did not draw in its own EGL context"; exit 1; }
    grep -Eq '^Display platform: xcb [(].*; OpenGL through xcb_glx [(]QT_XCB_GL_INTEGRATION[)]' "$UI_LOG" ||
      { ui_fail "glx: the Display platform line does not name the integration set before the start"; exit 1; }
    echo 'ok   glx: the view drew in its own EGL context; the start-up line names xcb_glx (QT_XCB_GL_INTEGRATION)'
  else
    grep -q "3D view: drawn in its own EGL context and read back into the window" "$UI_LOG" &&
      { ui_fail "egl: the view drew in its own EGL context, not with Qt's"; exit 1; }
  fi
  closed=$(grep -c 'its OpenGL resources let go in its own context$' "$UI_LOG")
  [ "$closed" -ge 6 ] || { ui_fail "$mode: only $closed of the six closed views let go in their own context"; exit 1; }
  screens=$(grep -c '^Screen shows the view: ' "$UI_LOG")
  [ "$screens" -ge 12 ] || { ui_fail "$mode: only $screens of the twelve screen checks were logged"; exit 1; }
  echo "ok   $mode: six tabs closed (×, middle click, tab menu, File › Close): the remaining views drew the same pictures"
  echo "ok   $mode: a state counted as broken rebuilt the view, told in words, the same picture"
  echo "ok   $mode: a design moved to a new window and dropped back, and the last one closed to the Start page and opened again: the views drew the same pictures"
}

for mode in $RUNS; do
  run "$mode"
done
unset QT_XCB_GL_INTEGRATION
ui_finish 'UI closing a design tab keeps the other 3D views (Qt'"'"'s EGL context and the view'"'"'s own with GLX)'
