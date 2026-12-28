#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp app/sketch/FieldClearance.cpp
# check-all sources: app/sketch/DrawTools.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-field-clear.mitcad-ui tools/ui-scripts/sketch-field-clear.json
# A drawing tool's value fields kept off the geometry it previews
# (mitcad#4283, GitHub mitcad/Mitcad#1439): a small turned rectangle's
# Height field moves outward, clear of the rectangle's sides, with a leader
# to its value; a large rectangle's fields stay on their values without a
# leader; a field whose value lies under the pointer still moves off it.
# Through the real UI, the input script
# tools/ui-scripts/sketch-field-clear.mitcad-ui on
# tools/ui-scripts/sketch-field-clear.json, in the Docked and the Floating
# layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-field-clear-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-field-clear.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-field-clear.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-field-clear.json" --save "$work/fields.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/fields.mitcad" "$work/fields-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/fields-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "value field driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|Sketch field" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Sketch field height placed leader:" \
    "$layout: the small turned rectangle's Height field off its sides, with a leader to its value"
  ui_expect_log "Sketch field width placed on-value:" \
    "$layout: the large rectangle's Width field on its value, without a leader"
  ui_expect_log "Sketch field height placed off-pointer:" "$layout: the Height field off the pointer"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating --chrome=floating
ui_finish "UI sketch value fields off the preview"
