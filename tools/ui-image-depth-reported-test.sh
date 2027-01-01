#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ImageReferenceView.cpp app/view/ImageDepthOrder.cpp app/view/ImageDepthOrder.hpp app/view/ImageReferences.cpp
# check-all sources: app/MainWindowImageReferences.cpp app/OcctViewer.cpp tools/ui-scripts/image-depth-reported.mitcad-ui tools/ui-joint-lib.sh
# Which image reference covers the other on the reported design of GitHub
# mitcad/Mitcad#2137 (mitcad#8110; the zip in github-2137/ under
# MITCAD_MITCAD_REPORTED, never committed; skipped without it): the file as it
# is and a copy with its two images in the other order, read just after each
# opens and after a plane's height was changed and set back. The steps are in
# tools/ui-scripts/image-depth-reported.mitcad-ui; tools/ui-image-depth-test.sh
# has the cases with images of its own.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-image-depth-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh" # reported_in_zip
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-image-depth-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
reported_in_zip github-2137 "$work"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/image-depth-reported.mitcad-ui
cp "$REPORTED" "$work/upper-first.mitcad" || exit 1
python3 - "$work" << 'SWAP' || { ui_fail 'the copy with the images in the other order'; exit 1; }
import json
import sys

with open(f"{sys.argv[1]}/upper-first.mitcad", encoding="utf-8") as file:
    design = json.load(file)
images = design["image_references"]
assert [image["name"] for image in images] == ["Upper (10 mm)", "Lower (0 mm)"], images
images.reverse()
with open(f"{sys.argv[1]}/lower-first.mitcad", "w", encoding="utf-8") as file:
    json.dump(design, file)
SWAP
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/upper-first.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'image depth driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the reported images, the nearer over the farther (mitcad#8110): every step of the script'
ui_finish 'UI image depth, reported'
