#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/FieldClearance.cpp app/sketch/SketchView.hpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-field-cards.mitcad-ui tools/ui-scripts/sketch-field-cards.json
# A sketch's value fields and its dimension value editor kept whole in the
# view and off the cards over it (mitcad#6950, GitHub mitcad/Mitcad#1983):
# a line's length beside the left and the right card, with a parameter
# chosen from the field's list, a labelled field, and the value editor of a
# new and of a placed dimension as it opens and grows; in a large and a
# small window. Each is compared with OcctViewer::coveredRects by the test
# driver's expect-sketch-value-clear, which also checks that a card (or the
# view's edge) would hide a part of it on its value. In the small window a
# length beside the left card keeps off an acquired point's mark and guide
# too (mitcad#7600, GitHub mitcad/Mitcad#2055). Through the real UI,
# the input script tools/ui-scripts/sketch-field-cards.mitcad-ui on
# tools/ui-scripts/sketch-field-cards.json, in the Docked layout (the
# view's edges) and the Floating one (the cards).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-field-cards-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-field-cards.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-field-cards.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-field-cards.json" --save "$work/cards.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design).
run_layout() {
  local layout=$1
  shift
  cp "$work/cards.mitcad" "$work/cards-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/cards-$layout.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "value field driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|Sketch field\|Sketch value" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

if ui_layout_part docked; then
  run_layout docked
  ui_expect_log "Sketch value box length kept off the view's edge" "docked: the length field whole in the view"
  ui_expect_log "Sketch value box editor kept off the view's edge" "docked: the value editor whole in the view"
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
  for side in left right; do
    ui_expect_log "Sketch value box length kept off a card at the $side" "floating: the length field off the $side card"
    ui_expect_log "Sketch value box editor kept off a card at the $side" "floating: the value editor off the $side card"
  done
  ui_expect_log "Sketch value box degree kept off a card at the right" "floating: a labelled field off the right card"
fi
ui_finish "UI sketch value fields off the cards"
