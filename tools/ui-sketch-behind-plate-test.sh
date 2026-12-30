#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/view/ProvisionalMesh.cpp app/view/SketchEntityBatch.cpp app/framework/CommandSessionCut.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/sketch/SketchSurface.cpp app/sketch/SketchSurface.hpp
# check-all sources: third_party/vcpkg-ports/opencascade/1840-tkopengl-lines-wider-than-a-pixel-in-a-core-profile-drawn-as-quads.patch
# check-all sources: tools/ui-scripts/sketch-behind-plate.mitcad-ui tools/ui-scripts/sketch-behind-plate.json
# A sketch's region, its selection and hover, and a cut's preview 5 mm behind
# a thin plate, seen zoomed far out at a shallow angle, and a joined tube's
# preview and a sketch's region on its inner wall (mitcad#7107): the design of
# tools/ui-scripts/sketch-behind-plate.json along (-0.457, 0.785, -0.419) at
# 10 mm per device pixel, where the plate keeps its own color over them, and
# in the isometric view at 1 mm, where the wall is filled without a gap. A
# sketch's point behind the plate, plain and selected, is hidden too, and those
# on a face and on its edge show whole in both views (mitcad#7897).
# Bodies and their hovers are tools/ui-hover-behind-plate-test.sh's.
# The input script tools/ui-scripts/sketch-behind-plate.mitcad-ui, in the
# Floating layout (the layouts draw the view alike).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-behind-plate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-behind-plate.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-behind-plate.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-behind-plate.json" --save "$work/sketch-behind-plate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
export MITCAD_TEST_CHROME=floating
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/sketch-behind-plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the sketch behind the plate driver timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep -n "TestDriver\|View body faces\|View hover\|View sketch and preview\|Selected\|Preview " "$UI_LOG" | tail -40 >&2
  ui_fail "the driver failed"
  exit 1
}
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "no sketch, point or preview shows through the plate, and a preview and a sketch's region fill the tube's wall"
ui_finish "UI sketches and previews behind a thin plate at a shallow angle"
