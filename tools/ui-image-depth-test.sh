#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ImageReferenceView.cpp app/view/ImageDepthOrder.cpp app/view/ImageDepthOrder.hpp app/view/ImageReferences.cpp
# check-all sources: app/MainWindowImageReferences.cpp app/OcctViewer.cpp app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/image-depth.mitcad-ui tools/ui-scripts/image-depth.json tools/cli
# Which of two image references covers the other in the view (mitcad#8110,
# GitHub mitcad/Mitcad#2137): the nearer one, from above and from below, in
# both orders of insertion, opaque, see-through and through the bodies. The
# steps are in tools/ui-scripts/image-depth.mitcad-ui, on a design that
# mitcad-cli makes (image-depth.json) and PNG files written here;
# tools/ui-image-depth-reported-test.sh does it on the reported design.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-image-depth-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-image-depth.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/image-depth.mitcad-ui
# PNG files of one color without an alpha channel, and half.png with one: its
# left half transparent.
python3 - "$work" << 'PNG' || { ui_fail 'the PNG files'; exit 1; }
import struct
import sys
import zlib


def png(name, width, height, kind, row):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    header = struct.pack(">IIBBBBB", width, height, 8, kind, 0, 0, 0)
    with open(f"{sys.argv[1]}/{name}.png", "wb") as out:
        out.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                  + chunk(b"IDAT", zlib.compress((b"\0" + row) * height)) + chunk(b"IEND", b""))


RED = b"\xff\x00\x00"
BLUE = b"\x00\x00\xff"
png("red", 40, 40, 2, RED * 40)
png("blue", 40, 40, 2, BLUE * 40)
png("red-tall", 26, 51, 2, RED * 26)
png("blue-tall", 26, 51, 2, BLUE * 26)
png("half", 40, 40, 6, (RED + b"\x00") * 20 + (RED + b"\xff") * 20)
PNG
design=$work/image-depth.mitcad
"$cli" run "$here/ui-scripts/image-depth.json" --save "$design" || { ui_fail 'mitcad-cli: the design'; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'image depth driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the nearer image covers the farther one (mitcad#8110): every step of the script'
ui_finish 'UI image depth'
