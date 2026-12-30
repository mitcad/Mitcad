#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/view-anaglyph-brightness.mitcad-ui tools/ui-scripts/view-anaglyph.json
# check-all sources: third_party/vcpkg-ports/opencascade/5172-tkopengl-stereo-pair-encoded-for-a-framebuffer-without-srgb.patch
# Anaglyph 3D keeps the mono picture's brightness (mitcad#5172, GitHub
# mitcad/Mitcad#1702): the input script
# tools/ui-scripts/view-anaglyph-brightness.mitcad-ui on the block that
# mitcad-cli makes (tools/ui-scripts/view-anaglyph.json): the background and
# the front face's mean luminance with View › Anaglyph 3D on within 5 % of
# the mono picture's, in the Dark theme in Shaded. It draws with Qt's own EGL
# context (X11 with Qt's EGL integration, the default).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-anaglyph-brightness-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-view-anaglyph-brightness.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
unset MITCAD_GRAPHICS_FALLBACK MITCAD_GRAPHICS_RESTARTS MITCAD_GRAPHICS_TRIED QT_XCB_GL_INTEGRATION QT_QPA_PLATFORM
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/view-anaglyph-brightness.mitcad-ui
"$cli" run "$here/ui-scripts/view-anaglyph.json" --save "$work/block.mitcad" || exit 1
ui_start_display
# The pointer away from the view: no face under it highlighted.
xdotool mousemove 5000 5000

ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'anaglyph brightness driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Anaglyph 3D as bright as the mono picture'
ui_finish 'UI Anaglyph 3D brightness'
