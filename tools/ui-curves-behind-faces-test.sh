#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/HiddenEdgeLines.cpp app/view/HiddenEdgeLines.hpp
# check-all sources: app/view/AnchoredDashes.cpp app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/curves-behind-faces.mitcad-ui tools/ui-scripts/curves-behind-faces.json
# Construction curves behind faces in Shaded with Hidden Edges and Wireframe
# with Hidden Edges (mitcad#8053, GitHub mitcad/Mitcad#2112): the backs of a
# Curve on Face and an Offset Curve round a cylinder are seen with nothing
# selected, and after a selection is cleared, with Selection Through Bodies
# on and off; their fronts stay solid.
# The input script tools/ui-scripts/curves-behind-faces.mitcad-ui on the
# design mitcad-cli makes from curves-behind-faces.json, in the Floating
# layout (the layouts draw the view alike).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curves-behind-faces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-curves-behind-faces.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/curves-behind-faces.mitcad-ui
"$cli" run "$here/ui-scripts/curves-behind-faces.json" --save "$work/curves-behind-faces.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
export MITCAD_TEST_CHROME=floating
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/curves-behind-faces.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the curves behind faces driver timed out"; exit 1; }
wait "$UI_RUNNER" || {
  grep -n "TestDriver\|View construction curves\|Selection through\|Visual style" "$UI_LOG" | tail -40 >&2
  ui_fail "the driver failed"
  exit 1
}
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "construction curves are drawn behind faces in both hidden-edge styles"
ui_finish "UI construction curves behind faces"
