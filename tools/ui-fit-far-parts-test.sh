#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/FarGroups.hpp app/view/FarGroupsView.cpp app/view/BodyStencil.cpp
# check-all sources: core/model-base/src/far_groups.rs core/ffi/src/view_groups.rs core/import/src/iam_far.rs
# check-all sources: core/ffi-imports/src/iam_import.rs core/ipt/src/testassembly.rs app/files/FileDialogs.cpp
# check-all sources: app/view/LiveTurntableView.cpp app/view/TurntableExport.cpp app/view/Snapshot.cpp
# check-all sources: app/view/LibraryPreview.cpp app/MainWindowMcpUi.cpp app/render/RenderImagePanel.cpp
# check-all sources: app/render/RenderBatch.cpp app/render/RenderWorker.cpp app/render/CyclesRenderer.cpp
# check-all sources: app/render/RenderMode.cpp app/render/RenderClient.cpp app/render/ShownScene.cpp app/render/DocumentScene.cpp
# check-all sources: app/view/ShownBoxes.hpp app/view/FarOrigin.hpp app/render/RenderMesh.cpp app/render/RenderScene.cpp
# check-all sources: tools/ui-scripts/fit-far-parts.mitcad-ui tools/ui-scripts/fit-far-parts-rendered.mitcad-ui
# check-all sources: tools/ui-image-stats.py tools/ui-step-times.awk app/render/FramePace.hpp
# Fit of an assembly with a part 26 000 km from the rest (mitcad#7093): the
# input scripts tools/ui-scripts/fit-far-parts.mitcad-ui and, for what is
# rendered, fit-far-parts-rendered.mitcad-ui on the test project's far.iam
# (test_exchange --write-iam). The near parts are in the
# view after the open and after F6, one hides what is behind it, and the far
# part selected and fitted is drawn where it is. View > Turntable and Export
# Turntable turn about the near parts (mitcad#7100): they are in the view
# after a part of a turn and in every exported frame, also in those of an
# exploded view that follow the parts while the view shows the far one. So
# are they (mitcad#7847) in a library component's preview, in the view that
# ui_camera's frame "shown" sets, and in Render All Shots' Right view, where
# the far part is in line with them, and Home view; and (mitcad#7852) in
# View > Rendered, in a render shot and in Export Turntable's rendered frames
# (mitcad#7853). The far part, selected and fitted, is a cube in View >
# Rendered. Cycles renders on the CPU.
#
# The two scripts run at the same time (mitcad#7903), each as a run of this
# file with a display, settings and an application of its own: neither needs
# what the other does, and one after the other they took 24 s.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fit-far-parts-test.sh
set -uo pipefail
half=${FIT_FAR_PARTS_HALF:-}
if [ -z "$half" ]; then
  shaded="" rendered=""
  # A stopped test stops both halves, which clean up after themselves.
  trap 'kill $shaded $rendered 2> /dev/null; wait; exit 143' TERM INT
  FIT_FAR_PARTS_HALF=shaded bash "$0" "$@" &
  shaded=$!
  # Not in the same moment: both would try the same display number.
  sleep 0.3
  FIT_FAR_PARTS_HALF=rendered bash "$0" "$@" &
  rendered=$!
  status=0
  wait "$shaded" || status=1
  wait "$rendered" || status=1
  exit "$status"
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
test_exchange=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-fit-far-parts.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# A 10 ms tick and a 20 ms settle after an input, the driver's own values
# without a display, in place of 50 and 250 ms (mitcad#7903): the turntables,
# pictures and renders took the steps from 61 with 15 inputs to 251 with 94,
# and most of the time they added was these pauses. The scripts wait for what
# each step shows (a logged line, the app at rest), and their pixel checks
# look again until they hold. The steps' times go to this test's log.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=20 MITCAD_TEST_STEP_TIMES=1
# The rendered view at half its width and height (mitcad#7669): the processor
# renders it, and the script asks how much a frame covers, which is logged in
# the view's pixels, not how sharp it is. The exported frames, the shots and
# the shaded view keep their sizes.
export MITCAD_RENDER_SAMPLES=4 MITCAD_RENDER_SCALE=0.5
mkdir -p "$UI_CONFIG/Mitcad"
# Smooth view transitions off: Fit and the standard views move the camera at
# once, not in a glide of frames.
printf '[render]\ndevice=cpu\n\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
# The images of an earlier run out of the way: Export would ask about its
# frames.
for folder in turn-frames explode-frames rendered-frames shots; do
  mkdir -p "$work/$folder" "$work/before/$folder"
  find "$work/$folder" -maxdepth 1 -name '*.png' -exec mv -f -t "$work/before/$folder" {} +
done
"$test_exchange" --write-iam "$work/iam" > "$work/write.log" 2>&1 ||
  { cat "$work/write.log"; ui_fail "test_exchange: the test assemblies"; exit 1; }
ui_start_display
script=fit-far-parts.mitcad-ui
[ "$half" = shaded ] || script=fit-far-parts-rendered.mitcad-ui
MITCAD_TEST_INPUT=$here/ui-scripts/$script \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/iam/far.iam"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the far parts driver timed out"; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|View: \|Fit: \|Library preview\|Render all shots" "$UI_LOG" | tail -40 >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
awk -f "$here/ui-step-times.awk" "$UI_LOG" | sed "s/^/$half: /"
ui_expect_log 'TestDriver: done' "$script: the near parts framed and drawn right, the far part fitted when selected"
# Every exported frame and rendered shot shows the near cubes: areas that are
# no background, without the thin lines of a grid. A shot is 320 x 240 and
# fitted to the three cubes: about 750 such pixels for each in the Right view,
# so the least it takes is more than two of them give. Four images at a time.
check_images() {
  python3 -I - "$here/ui-image-stats.py" "$work" "$half" <<'PY'
from concurrent.futures import ProcessPoolExecutor
import importlib.util
import multiprocessing
from pathlib import Path
import sys

spec = importlib.util.spec_from_file_location("stats", sys.argv[1])
stats = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stats)


def filled_pixels(job):
    """The image's size and its pixels inside areas that are no background."""
    path, _, _ = job
    width, height, bpp, rows = stats.read_png(str(path))
    mask = stats.object_mask([list(zip(row[0::bpp], row[1::bpp], row[2::bpp])) for row in rows])
    filled = sum(all(at in mask for at in ((x - 2, y), (x + 2, y), (x, y - 2), (x, y + 2))) for x, y in mask)
    return (width, height), filled


images_of = {
    "shaded": (
        ("turn-frames", "frame-*.png", 4, (640, 360), 500),
        ("explode-frames", "frame-*.png", 4, (640, 360), 500),
    ),
    "rendered": (
        ("rendered-frames", "frame-*.png", 2, (640, 360), 500),
        ("shots", "*-Near.png", 1, (320, 240), 1800),
        ("shots", "*-Right.png", 1, (320, 240), 1800),
        ("shots", "*-Home.png", 1, (320, 240), 1800),
    ),
}
jobs = []
for name, images, count, size, least in images_of[sys.argv[3]]:
    folder = Path(sys.argv[2]) / name
    frames = sorted(folder.glob(images))
    if len(frames) != count:
        sys.exit(f"{folder.name}: {len(frames)} of {images}, not {count}")
    jobs += [(frame, size, least) for frame in frames]
# Forked: this script comes from stdin, so a new process could not read it.
with ProcessPoolExecutor(4, mp_context=multiprocessing.get_context("fork")) as pool:
    results = list(pool.map(filled_pixels, jobs))
for (frame, size, least), (found, filled) in zip(jobs, results):
    name = f"{frame.parent.name}/{frame.name}"
    if found != size:
        sys.exit(f"{name}: {found[0]} x {found[1]}, not {size[0]} x {size[1]}")
    if filled < least:
        sys.exit(f"{name}: {filled} pixels of parts, the near parts are not in it")
    print(f"ok   {name}: {filled} pixels of parts")
PY
}
check_images || ui_fail "the near parts are not in every exported frame and rendered shot"
# The last finished frame rendered about the far cube, seen from the isometric
# direction: a cube's outline there is a hexagon sqrt(3)/2 as wide as high that
# fills three quarters of its box.
check_far_cube() {
  python3 -I - "$UI_LOG" <<'PY'
import re
import sys

seen, frame, cubes = False, None, []
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
    if "Render scene about " in line:
        seen = "a group far away" in line
    elif "Rendered view off" in line:
        seen = False
    if not seen:
        continue
    found = re.search(r"Render frame view (\d+) \S+ samples 4 denoised covers (\S+),(\S+) (\S+),(\S+)", line)
    if found:
        frame = [float(value) for value in found.groups()]
    found = re.search(r"Render brightness view (\d+) samples 4: \S+ over (\d+) pixels", line)
    if found and frame and frame[0] == float(found.group(1)):
        cubes.append((frame[3] - frame[1], frame[4] - frame[2], int(found.group(2))))
if not cubes:
    sys.exit("no finished frame about the far part")
width, height, pixels = cubes[-1]
print(f"the far part rendered: {width:.0f} x {height:.0f}, {pixels} pixels")
if not (0.83 <= width / height <= 0.90 and 0.70 <= pixels / (width * height) <= 0.80):
    sys.exit("the far part is no cube in the rendered view")
PY
}
if [ "$half" = rendered ]; then
  check_far_cube || ui_fail "the far part is not rendered as a cube"
fi
ui_finish "UI Fit with parts far away, $half"
