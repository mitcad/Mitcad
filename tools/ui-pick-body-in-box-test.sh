#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/view/PickSpread.hpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp
# check-all sources: tools/ui-scripts/pick-body-in-box.mitcad-ui tools/ui-scripts/pick-body-in-box.json
# A body inside another body's box, both of one occurrence, picked as a
# body in the view (mitcad#3583, the native case of mitcad#3507): a cube
# of which only a corner pokes out of a cylinder, in Move/Copy's Objects
# with Move Object Bodies. Its pick place, found by the points spread over
# its faces, takes the cube; a click on its face 2 pixels beside the
# cylinder's outline takes the cube, not the cylinder. The input script
# tools/ui-scripts/pick-body-in-box.mitcad-ui on the design mitcad-cli
# makes from tools/ui-scripts/pick-body-in-box.json, in the Floating and
# then the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-body-in-box-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-pick-body-in-box.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/pick-body-in-box.mitcad-ui
"$cli" run "$here/ui-scripts/pick-body-in-box.json" --save "$work/pick-body-in-box.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  export MITCAD_TEST_CHROME=$chrome
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/pick-body-in-box.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the body-in-box pick driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "the cube inside the cylinder's box is picked by its own faces ($chrome)"
done
ui_finish "UI pick of a body inside another body's box"
