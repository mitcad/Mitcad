#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/OriginPlaneNames.cpp app/view/OriginPlaneNames.hpp app/view/ViewController.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: app/framework/CommandItemText.cpp app/framework/Selection.cpp tools/cli
# check-all sources: tools/ui-scripts/origin-plane-names.mitcad-ui
# check-all sources: tools/ui-scripts/origin-plane-names-reopen.mitcad-ui
# The origin planes' names (mitcad#3284, GitHub mitcad/Mitcad#1088):
# Preferences › Display › Origin planes › Names… through the real UI, the
# input script tools/ui-scripts/origin-plane-names.mitcad-ui on a design
# with a sketch on XZ extruded: three names rename the Browser's Origin
# rows, each named row starts Create Sketch on its own plane, a cleared
# name gives the built-in label back, the body stays as it was, and the
# design is left unchanged. Then MitCad starts again on it
# (tools/ui-scripts/origin-plane-names-reopen.mitcad-ui): the names kept,
# the sketch on XZ and the body rebuilt as before, and a new design's Origin
# rows named the same.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-origin-plane-names-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-origin-plane-names.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
# A 10 x 20 mm rectangle on XZ, extruded 5 mm: 1000 mm3, 5 mm deep along Y.
cat > "$work/planes.json" << 'EOF'
[
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}
]
EOF
"$cli" run "$work/planes.json" --save "$work/planes.mitcad" || exit 1

# wait_driver what: the input script run to its end.
wait_driver() {
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/origin-plane-names.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/planes.mitcad"
wait_driver 'origin plane names'
ui_expect_log 'Preferences: origin plane names XY Top, XZ Front, YZ Right' 'three names saved'
ui_expect_log 'Sketch started on xy, origin ' 'Top starts a sketch on XY'
ui_expect_log 'Sketch started on yz, origin ' 'Right starts a sketch on YZ'
ui_expect_log 'Preferences: origin plane names XY Top, XZ built-in, YZ Right' 'Front cleared, the others kept'
ui_expect_log 'TestDriver: done' 'the names rename the Browser rows and pick the planes they name'

# MitCad again, on the same design: the names kept.
export MITCAD_TEST_INPUT=$here/ui-scripts/origin-plane-names-reopen.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/planes.mitcad"
wait_driver 'origin plane names after a restart'
UI_MARK=0
ui_expect_log 'TestDriver: done' 'after a restart the names kept, the design rebuilt as before, a new design named alike'
ui_finish 'UI origin plane names'
