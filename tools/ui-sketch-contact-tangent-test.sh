#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/CurveContact.cpp app/sketch/DrawTools.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchSnap.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-contact-tangent.mitcad-ui tools/ui-scripts/sketch-contact-tangent.json
# A circle or an arc drawn or dragged against another one becomes tangent to
# it (mitcad#8098, GitHub mitcad/Mitcad#2111), with the tools and the pointer
# themselves on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-contact-tangent.json): the reported circle inside
# another, a rim and an arc dragged against one, and the three arc tools, in the
# Floating and the Docked layout. The steps are
# tools/ui-scripts/sketch-contact-tangent.mitcad-ui; which places count as
# touching is app.unit's curveContactTests.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-contact-tangent-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-contact-tangent.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# As tools/ui-sketch-snap-hold-test.sh: the script waits for what each step
# shows, never for a time, and reads no pixels of the view.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_VIEWPORT_SCALE=0.5
export MITCAD_LOG_TIMING=1 # "Timing sketch drag step": a step is worked out
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-contact-tangent.mitcad-ui
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  "$cli" run "$here/ui-scripts/sketch-contact-tangent.json" --save "$work/contact-$chrome.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/contact-$chrome.mitcad"
  for _ in $(seq 1 300); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "contact tangent driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|Tangent preview\|Drag\|Constraint\|Added" "$UI_LOG" | tail -60 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "circles and arcs drawn or dragged against another are tangent ($chrome)"
done
ui_finish 'UI sketch Tangent of a circle or arc drawn or dragged against another'
