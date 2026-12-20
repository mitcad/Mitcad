#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PrimitiveCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/primitive.rs geometry/src/primitive.cpp
# check-all sources: app/resources/layout/default.json tools/ui-scripts/primitive-tube.mitcad-ui
# Tube (mitcad#5761): in an empty design, Tube opened from the Solid tab's
# Create group (after Cylinder) and placed on the XY plane with its
# defaults is one body of 1080 pi mm3 with four faces; edited, its values
# come back, an Inner Diameter not below Outer Diameter is refused in words
# and 12 mm makes it 1920 pi mm3; Undo and Redo go back and forth. The
# shared steps are tools/ui-scripts/primitive-tube.mitcad-ui; the Windows
# twin is tools/ui-windows-primitive-tube-test.ps1, the macOS one
# tools/ui-macos-primitive-tube-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-primitive-tube-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-primitive-tube.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_VOLUMES=1
export MITCAD_TEST_INPUT=$here/ui-scripts/primitive-tube.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'primitive tube driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -E 'TestDriver|Tube|Volume|volume' "$UI_LOG" | tail -16 >&2; exit 1; }
grep -E '^(Added Tube|Edited F1)|[Vv]olume' "$UI_LOG" | sed 's/^/     /'
ui_expect_log 'TestDriver: done' 'a tube from the Create group placed on XY and edited, its volumes, faces and refusal'
ui_finish 'UI primitive tube'
