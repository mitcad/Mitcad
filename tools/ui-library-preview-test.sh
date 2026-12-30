#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/LibraryPreview.cpp app/view/Snapshot.cpp app/OcctViewer.hpp
# check-all sources: app/files/MainWindowLibraries.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/library-preview.mitcad-ui tools/ui-scripts/library-preview.json
# Publish to Library's preview (mitcad#5612) through the real UI, the input
# script tools/ui-scripts/library-preview.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/library-preview.json: a box of 20 x 20
# x 10 mm, a construction plane through it and a sketch's circle round it,
# with the origin, the grid and the orientation cube in the view). The
# preview was the view's own frame, the cube cut at its edge, the origin's
# arrows, the grid and the construction planes round a small model; now:
#   - it is a square of 512 pixels on a transparent background, with what
#     is drawn of it (OcctViewer::libraryPreview's log line) inside its
#     edges: no grid, plane or circle reaching them, no cube in a corner,
#     and no profile fill: the circle's, and its faint copy drawn through
#     the box, covered the whole square at a fifth of its opacity when
#     only a list of overlays was hidden;
#   - the box fills it, fitted (its larger side at least 320 pixels);
#   - the overlays were hidden from the view for it: at least the grid, the
#     plane and the sketch's circle (their view affinity), and the view
#     shows them as before after it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-preview-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-library-preview.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/library-preview.mitcad-ui
"$cli" run "$here/ui-scripts/library-preview.json" --save "$work/library-preview.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run library-preview.json failed"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/library-preview.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'library preview driver timed out'; exit 1; }
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the library preview driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the preview taken'
[ -s "$work/preview.png" ] || ui_fail "no preview saved as $work/preview.png"

line=$(grep -oE '^Library preview 512 x 512: the bodies at [0-9]+,[0-9]+ to [0-9]+,[0-9]+ \([0-9]+ overlays left out\)' \
  "$UI_LOG" | tail -1)
[ -n "$line" ] || ui_fail "no preview of 512 x 512 with the bodies drawn: $(grep '^Library preview' "$UI_LOG" | tail -1)"
read -r x0 y0 x1 y1 hidden <<< "$(sed -E 's/.* at ([0-9]+),([0-9]+) to ([0-9]+),([0-9]+) \(([0-9]+) .*/\1 \2 \3 \4 \5/' <<< "$line")"
echo "     $line"
[ "$x0" -ge 4 ] && [ "$y0" -ge 4 ] && [ "$x1" -le 507 ] && [ "$y1" -le 507 ] ||
  ui_fail "something is drawn up to the preview's edge ($x0,$y0 to $x1,$y1 of 512 x 512): an overlay of the view"
echo "ok   nothing reaches the preview's edges (no grid, plane, circle or cube)"
wide=$((x1 - x0)) high=$((y1 - y0))
[ "$wide" -ge 320 ] || [ "$high" -ge 320 ] || ui_fail "the box is not fitted: ${wide} x ${high} pixels of 512 x 512"
echo "ok   the box fills the preview (${wide} x ${high} pixels)"
[ "$hidden" -ge 3 ] || ui_fail "only $hidden overlays left out (the grid, the plane and the sketch at least)"
echo "ok   $hidden overlays left out of it, and in the view again after it (compared in the script)"
ui_finish 'UI library preview'
