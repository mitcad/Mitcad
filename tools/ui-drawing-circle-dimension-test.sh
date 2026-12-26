#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations/view_arcs.rs
# check-all sources: core/model/src/drawing/annotate_def.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-circle-dimension.mitcad-ui tools/ui-scripts/drawing-circle-dimension.json
# Dimensions of a Circle drawn in a drawing's view (mitcad#6705) through
# the real UI, the input script
# tools/ui-scripts/drawing-circle-dimension.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-circle-dimension.json: a plate
# with a hole in its middle and one a parameter's distance beside it): the
# pointer names a pitch circle "Circle in View" and a click dimensions its
# diameter; a second circle's center is named and dimensioned to the
# plate's side; the diameter follows the hole and is in the exported PDF.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-circle-dimension-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-circle-dimension.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-circle-dimension.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-circle-dimension.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'circle dimension driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing hover words: Circle in View' 'the drawn circle under the pointer'
ui_expect_log 'Drawing hover words: Center of Circle in View' "the drawn circle's center under the pointer"
ui_expect_log '3 = Ø70 PCD' "the circle's diameter followed the hole"
# The PDF writes its texts uncompressed, in WinAnsi (Ø is the byte 0xD8); the
# value and the text after it are texts of their own.
LC_ALL=C grep -aqF $'(\xd870)' "$work/sheet.pdf" || { ui_fail 'the PDF has no diameter of the circle'; exit 1; }
LC_ALL=C grep -aqF '(PCD)' "$work/sheet.pdf" || { ui_fail 'the PDF has no text after the diameter'; exit 1; }
ui_expect_log 'TestDriver: done' 'a drawn circle dimensioned, followed and exported'
ui_finish 'UI drawing dimensions of a drawn circle'
