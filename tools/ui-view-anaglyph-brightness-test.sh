#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/view-anaglyph-brightness.mitcad-ui tools/ui-scripts/view-anaglyph.json
# check-all sources: third_party/vcpkg-ports/opencascade/5172-tkopengl-stereo-pair-encoded-for-a-framebuffer-without-srgb.patch
# Anaglyph 3D keeps the mono picture's brightness (mitcad#5172, GitHub
# mitcad/Mitcad#1702): the shared input script
# tools/ui-scripts/view-anaglyph-brightness.mitcad-ui (also run by
# tools/ui-windows-view-anaglyph-brightness-test.ps1) on the block that
# mitcad-cli makes (tools/ui-scripts/view-anaglyph.json): the background and
# the front face's mean luminance with View › Anaglyph 3D on within 5 % of
# the mono picture's, in the Dark theme in Shaded, Shaded with Visible
# Edges and Wireframe, and in the Light theme. Two runs:
#   egl  Qt's own EGL context (X11 with Qt's EGL integration, the default),
#        which OCCT draws with;
#   glx  X11 with GLX (QT_XCB_GL_INTEGRATION=xcb_glx), the view drawn in
#        its own EGL context and read back into the window (mitcad#2292).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-anaglyph-brightness-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-view-anaglyph-brightness.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
unset MITCAD_GRAPHICS_FALLBACK MITCAD_GRAPHICS_RESTARTS MITCAD_GRAPHICS_TRIED QT_XCB_GL_INTEGRATION QT_QPA_PLATFORM
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/view-anaglyph-brightness.mitcad-ui
"$cli" run "$here/ui-scripts/view-anaglyph.json" --save "$work/block.mitcad" || exit 1
ui_start_display
# The pointer away from the view: no face under it highlighted.
xdotool mousemove 5000 5000

# run egl|glx: the shared steps in one start of the application.
run() {
  if [ "$1" = glx ]; then
    export QT_XCB_GL_INTEGRATION=xcb_glx
  else
    unset QT_XCB_GL_INTEGRATION
  fi
  ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
  if [ "$1" = glx ]; then
    ui_expect_log '3D view: drawn in its own EGL context and read back into the window' \
      "$1: the view draws in its own EGL context"
  fi
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: anaglyph brightness driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$1: Anaglyph 3D as bright as the mono picture"
  ui_finish "UI Anaglyph 3D brightness ($1)"
  ui_stop_app
}

run egl
run glx
unset QT_XCB_GL_INTEGRATION
echo 'PASS: UI Anaglyph 3D brightness'
