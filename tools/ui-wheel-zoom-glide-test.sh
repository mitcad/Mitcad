#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/WheelZoomGlide.hpp
# check-all sources: app/framework/PaneMotion.cpp app/framework/PaneMotion.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp
# check-all sources: tools/ui-scripts/wheel-zoom-glide.mitcad-ui
# check-all sources: tools/ui-scripts/wheel-zoom-glide-reduced.mitcad-ui
# check-all sources: tools/ui-scripts/wheel-zoom-glide-dense.mitcad-ui
# check-all sources: tools/ui-wheel-zoom-glide-lib.sh tools/cli
# Smooth wheel zoom (mitcad#3367) through the real view on the demo block:
# tools/ui-scripts/wheel-zoom-glide.mitcad-ui with the system's reduced
# motion off, where the cursor's point stays put, notches sent together
# glide over several frames to the zoom of the notches taken one by one,
# and notches both ways end at their sum; then
# wheel-zoom-glide-reduced.mitcad-ui with reduced motion on, where the
# wheel zooms at once. The notches of one glide go in one driver action
# (wheel-notches), so that a busy machine cannot end a glide between them,
# and each frame of a glide counts as 16 ms
# (MITCAD_TEST_WHEEL_GLIDE_FRAME_MS, mitcad#3487), so that a glide takes the
# same frames however slowly a busy machine draws them.
#
# Then, on a made design of 256 spheres, which draws slower than the block,
# wheel-zoom-glide-dense.mitcad-ui with the glide's own clock: the same final
# zooms, the cursor's point kept with Zoom about the cursor, and a reversal
# right after a notch that ends where the view was (mitcad#3487). The same
# script on the dense reported design is a test of its own,
# tools/ui-wheel-zoom-glide-reported-test.sh (mitcad#6061).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wheel-zoom-glide-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-wheel-zoom-glide-lib.sh"
root=$(cd "$here/.." && pwd)
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-wheel-zoom-glide.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=20 MITCAD_TEST_SETTLE_MS=0
ui_start_display
for run in wheel-zoom-glide:0 wheel-zoom-glide-reduced:1; do
  script=${run%%:*}
  export MITCAD_REDUCED_MOTION=${run##*:}
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  export MITCAD_TEST_WHEEL_GLIDE_FRAME_MS=16
  echo "=== $script"
  ui_start_app --ui=qt --no-mcp --demo
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|View wheel' "$UI_LOG" | tail -20 >&2; ui_fail "$script: the driver failed"; exit 1; }
  UI_RUNNER=""
  if [ "$MITCAD_REDUCED_MOTION" = 0 ]; then
    ui_expect_log 'View wheel zoom glided: 3 wheel step(s) over 16 frame(s)' "$script: three notches glide to their zoom"
  fi
  ui_expect_log 'TestDriver: done' "$script: the steps completed"
done

# The made dense design: a sphere and a rectangular pattern of it, 16 x 16.
cat > "$work/dense.json" << 'JSON'
[
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [0, 0], "diameter": 20,
    "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "rectangular_pattern",
    "objects": {"type": "bodies", "bodies": ["F1.b0"]},
    "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 16, "distance": 30},
    "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 16, "distance": 30},
    "distance_type": "spacing"}},
  {"expect": {"bodies": 256}}
]
JSON
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
"$cli" run "$work/dense.json" --save "$work/dense.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }
glide_on_dense_design "$work/dense.mitcad"
ui_finish 'UI wheel zoom glide'
