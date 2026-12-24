#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-midpoint-dimensions.mitcad-ui tools/ui-scripts/sketch-midpoint-dimensions.json
# check-all sources: tools/ui-scripts/sketch-midpoint-dimensions-reported.mitcad-ui
# Sketch Dimension from a slot's middle and its rounded ends' tips
# (mitcad#4587): the input script
# tools/ui-scripts/sketch-midpoint-dimensions.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-midpoint-dimensions.json, a
# free slot held level): the dashed centre line's middle positioned by
# driving horizontal and vertical distances, the full span set tip to tip
# (Midpoint from the right-click menu at one tip, a click at the other),
# the centre line's driven length after it, undo and redo.
# Then, when the private test files have it (MITCAD_MITCAD_REPORTED,
# cloud-1801/; never committed), the reported design
# (tools/ui-scripts/sketch-midpoint-dimensions-reported.mitcad-ui), its
# archive and design found by their content ids: driven dimensions from
# the slot's middle to a corner and from tip to tip.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-midpoint-dimensions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-midpoint-dimensions.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}

# run_script script design: the input script on the design, to its end.
run_script() {
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$2"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch midpoint dimensions driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

"$cli" run "$here/ui-scripts/sketch-midpoint-dimensions.json" --save "$work/midpoint-dimensions.mitcad" || exit 1
ui_start_display

echo "--- A free slot positioned from its middle and sized tip to tip"
run_script "$here/ui-scripts/sketch-midpoint-dimensions.mitcad-ui" "$work/midpoint-dimensions.mitcad"
# The script waits for each dimension's log line and checks the model; the
# lines below name the steps.
ui_expect_log 'Context menu: Midpoint | Center | Tangent Near | Tangent Far' "the menu at a tip offers Midpoint and keeps the arc's sides"
ui_expect_log ' length = 34.00' 'the span typed tip to tip sets the centre line to it less the width'
ui_expect_log 'TestDriver: done' "the slot's middle positioned, its span set, undo and redo"

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-1801/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = c7507a47 ] && { archive=$candidate; break; }
done
if [ -n "$archive" ]; then
  echo "--- The reported design: its slot's middle and tips"
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
  reported=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = 968637a0 ] && { reported=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$reported" ] || { ui_fail 'the reported archive holds no design 968637a0'; exit 1; }
  run_script "$here/ui-scripts/sketch-midpoint-dimensions-reported.mitcad-ui" "$reported"
  # From the slot's middle toward the corner on its left: stored and
  # logged reversed (mitcad#5804).
  ui_expect_log ' horizontal_distance reversed = 8.00' "the slot's middle measured from the corner"
  ui_expect_log ' distance = 12.00' "the slot's full span measured tip to tip"
  ui_expect_log 'TestDriver: done' 'the reported slot'
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1801)"
fi

ui_finish 'UI Sketch Dimension from a slot middle and its tips'
