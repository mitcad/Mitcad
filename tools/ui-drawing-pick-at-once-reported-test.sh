#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingSheetView.cpp app/framework/HangWatchdog.cpp
# check-all sources: app/framework/TestDriverSketch.cpp core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-api/src/drawing_annotations/pick_cache.rs core/model-api/src/drawing_silhouettes.rs
# check-all sources: tools/ui-scripts/drawing-pick-at-once-reported.mitcad-ui tools/ui-scripts/drawing-pick-at-once-reported.json
# An annotation tool's first click on a large exploded assembly view at once
# (mitcad#5262; the case of mitcad#4888 and mitcad#5041) through the real
# UI, on the reported design of cloud report 1907 when the private test
# files have it (MITCAD_MITCAD_REPORTED, cloud-1907/; never committed; its
# archive and design found by their content ids, the test skipped without
# them), with the hang watchdog at its 5 s (MITCAD_HANG_WATCHDOG_MS): the
# drawing opened, Balloon started and an edge of the exploded view clicked
# at once, while the job preparing the tool's picks runs (the driver's
# drawing-sheet-click-now), the pick answered and the balloon placed; then
# Dimension the same way. No line of the hang watchdog from a tool's start
# on (the input script tools/ui-scripts/drawing-pick-at-once-reported.mitcad-ui
# says how). Noted for a reader: whether a click waited for the job, the
# job's time, the times of the sheet's jobs, and a hang watchdog's line
# before a tool started (the design and its drawing opened), which does not
# fail the test.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-pick-at-once-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-1907/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 64383fc4 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1907)"
  echo "PASS: UI drawing pick at once on the reported design (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-pick-at-once-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = e15ae02d ] && { design=$candidate; break; }
done < <(find "$work/reported" -type f -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design e15ae02d'
"$cli" run "$here/ui-scripts/drawing-pick-at-once-reported.json" --open "$design" \
  --save "$work/pick-at-once.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-pick-at-once-reported.mitcad-ui
# The hang watchdog on at the threshold a user's session has.
export MITCAD_HANG_WATCHDOG_MS=5000
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pick-at-once.mitcad"
for _ in $(seq 1 6000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing pick at once driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# For a reader: the prepare job, whether a click waited for it, the sheet's
# jobs, and the hang watchdog's lines of the whole run.
grep -E "^(Drawing picks (prepared|not prepared)|Drawing click waits for the picks|Drawing picked |Computing (drawing sheet|drawing picks|add_drawing_annotation)[^ ]* done in|Drawing sheet drawn|UI not responding|UI responding again)" \
  "$UI_LOG" | sed 's/^/note: /' | head -40
grep -F '[hang watchdog]' "$UI_LOG" | sed 's/^/note: /' | head -10
ui_expect_log 'Drawing tool: Balloon' 'Balloon started'
ui_expect_log 'Drawing tool: Dimension' 'Dimension started'
ui_expect_log 'TestDriver: done' "each tool's first click on the exploded view answered with no line of the hang watchdog"
ui_finish "UI drawing pick at once on the reported design"
