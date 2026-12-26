#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/hole_callouts.rs
# check-all sources: core/model-drawing/src/hole_words.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-hole-pattern-callout.mitcad-ui tools/ui-scripts/drawing-hole-pattern-callout.json
# A hole callout's Pitch Circle and Angular Spacing boxes and the
# placeholders of its Replace Value (mitcad#6706, GitHub #1930) through the
# real UI, the input script tools/ui-scripts/drawing-hole-pattern-callout.mitcad-ui
# on a design that mitcad-cli makes (drawing-hole-pattern-callout.json: a
# plate with a hole patterned round a circle and a hole alone, a callout on
# each): the boxes of the hole alone are unavailable; those of the pattern's
# add the circle's diameter and EQSP; a template typed into Replace Value is
# filled from the holes, a placeholder MitCad does not know named in the
# panel; the pattern's count changed, the callout follows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-hole-pattern-callout-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-hole-pattern-callout.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-hole-pattern-callout.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-hole-pattern-callout.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hole pattern callout driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Pitch Circle unavailable, Angular Spacing unavailable' 'no circle for the hole alone'
ui_expect_log '"pitch_circle":true' 'the pitch circle asked for'
ui_expect_log 'Angular Spacing on, unknown <pdc>' 'the unknown placeholder named'
ui_expect_log 'TestDriver: done' 'the callout counts the pattern and follows it'
ui_finish 'UI drawing hole pattern callout'
