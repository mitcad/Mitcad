#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TurntableDialog.cpp app/view/TurntableExport.cpp app/view/Snapshot.cpp
# check-all sources: app/view/SnapshotDialog.cpp app/view/ViewSnapshot.cpp app/render app/framework/TestDriverWindowFit.cpp tools/cli
# check-all sources: tools/ui-scripts/turntable-rendered-view.mitcad-ui tools/ui-scripts/turntable.json
# check-all sources: app/MainWindowMcpUi.cpp tools/ui-mcp-live.py tools/ui-image-stats.py
# Export Turntable with "The view's visual style" while the view is
# rendered (mitcad#4886, GitHub mitcad/Mitcad#1654) through the real UI:
# tools/ui-scripts/turntable-rendered-view.mitcad-ui on the block that
# mitcad-cli makes (tools/ui-scripts/turntable.json). In the Rendered view
# Export Snapshot of the view's aspect keeps the rendered image, and the
# turntable's 4 frames of 120 x 200 (another aspect than the view's) are
# rendered by the render worker through the turned camera; in the shaded
# view the same frames come from the view. Both dialogs show no & as text,
# and each Export Turntable proposes its frames' folder beside the design,
# never inside the last frames' folder. In the Render workspace (mitcad#4953),
# four 320 x 180 frames make a full turn after the live render converges.
# While rendered frames are made, the live rendered view rests (mitcad#5741):
# its worker stops and a new one starts after the export.
# The live MCP offscreen picture of a different aspect draws the bodies.
# Check each exported image's dimensions and that each turntable's frames
# have different pixels. Run both layouts with Cycles on the CPU.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-turntable-rendered-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-turntable-rendered-view.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_RENDER_SAMPLES=4
export MITCAD_TEST_INPUT=$here/ui-scripts/turntable-rendered-view.mitcad-ui
mkdir -p "$UI_CONFIG/Mitcad"
jq '. + [{cmd: "set_render_settings", ground: {shadows: false}, output: {samples: 4}}]' \
  "$here/ui-scripts/turntable.json" > "$work/turntable.json" || exit 1
ui_start_display

offscreen_picture() {
  python3 -I - "$here" "$cli" "$MITCAD_TEST_WORK" <<'PY'
import importlib.util
import os
from pathlib import Path
import sys

here, cli, work = sys.argv[1:]
spec = importlib.util.spec_from_file_location("live", Path(here) / "ui-mcp-live.py")
live = importlib.util.module_from_spec(spec)
spec.loader.exec_module(live)
bridge = live.Bridge(cli, dict(os.environ), Path(work) / "bridge.stderr.log")
try:
    bridge.initialize()
    picture = bridge.tool("ui_screenshot", {"width": 160, "height": 240, "path": "workspace-offscreen.png"})
    live.check((picture["width"], picture["height"]) == (160, 240), f"Incorrect picture size: {picture}")
    bridge.finish()
finally:
    bridge.stop()
PY
}

check_images() {
  python3 -I - "$here" "$MITCAD_TEST_WORK" <<'PY'
import importlib.util
from pathlib import Path
import sys

here, work = map(Path, sys.argv[1:])
spec = importlib.util.spec_from_file_location("stats", here / "ui-image-stats.py")
stats = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stats)
view_width, view_height, _, _ = stats.read_png(str(work / "workspace-live.png"))
if abs((320 / 180) / (view_width / view_height) - 1) <= 0.01:
    sys.exit(f"The live view has the turntable's aspect: {view_width} x {view_height}")
for folder, size in (("turntable-rendered-frames", (120, 200)),
                     ("shaded-frames", (120, 200)),
                     ("render-workspace-frames", (320, 180))):
    seen = set()
    for frame in sorted((work / folder).glob("frame-*.png")):
        width, height, _, rows = stats.read_png(str(frame))
        if (width, height) != size:
            sys.exit(f"{frame}: expected {size}, got {(width, height)}")
        pixels = b"".join(rows)
        if pixels in seen:
            sys.exit(f"{frame}: same pixels as an earlier frame")
        seen.add(pixels)
    if len(seen) != 4:
        sys.exit(f"{folder}: expected 4 frames, got {len(seen)}")
    print(f"ok   {folder}: 4 different PNG images of {size[0]} x {size[1]}")
width, height, _, _ = stats.read_png(str(work / "workspace-offscreen.png"))
if (width, height) != (160, 240):
    sys.exit(f"Incorrect offscreen PNG dimensions: {width} x {height}")
print("ok   offscreen MCP PNG of 160 x 240")
PY
}

run_layout() {
  local layout=$1 design
  ui_instance "$layout"
  export MITCAD_TEST_WORK=$work/$layout
  export MITCAD_MCP_DISCOVERY_DIR=$MITCAD_TEST_WORK/discovery
  mkdir -p "$MITCAD_TEST_WORK"
  printf '[render]\ndevice=cpu\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
  design=$MITCAD_TEST_WORK/turntable-rendered.mitcad
  "$cli" run "$work/turntable.json" --save "$design" || ui_fail "mitcad-cli ($layout)"
  ui_start_app --ui=qt "--chrome=$layout" --mcp-folder "$MITCAD_TEST_WORK" --open "$design"
  # The driver reaches this picture only once the live Render workspace is
  # ready, then waits for our MCP output before starting the last turntable.
  for _ in $(seq 1 2000); do
    [ ! -s "$MITCAD_TEST_WORK/workspace-live.png" ] || break
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  [ -s "$MITCAD_TEST_WORK/workspace-live.png" ] || ui_fail "the Render workspace did not converge ($layout)"
  offscreen_picture || ui_fail "MCP offscreen picture ($layout)"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "turntable rendered view driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "turntable rendered view driver failed ($layout)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "turntable rendered view ($layout): every step of the script"
  check_images || ui_fail "turntable frame and offscreen PNG checks ($layout)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI turntable rendered view'
