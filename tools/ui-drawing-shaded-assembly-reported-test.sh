#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/drawings/MainWindowDrawings.cpp core/model-api/src/drawings.rs core/model-api/src/drawing_spacing.rs
# check-all sources: tools/ui-scripts/drawing-shaded-assembly-reported.mitcad-ui tools/ui-scripts/drawing-shaded-assembly-reported.json
# A sheet of shaded assembly views kept responsive (mitcad#4558) through
# the real UI, on the reported design of cloud report 1786 when the private
# test files have it (MITCAD_MITCAD_REPORTED, cloud-1786/; never committed;
# its archive and design found by their content ids, the test skipped
# without them): opened, its two shaded views painted into layers on
# workers; a balloon dragged with the pointer and dropped as reported (its
# preview at the pointer, mitcad#4659) and a view's Shaded turned off and
# on again without the areas sent, read or painted again where they did
# not change (the input script
# tools/ui-scripts/drawing-shaded-assembly-reported.mitcad-ui says how).
# The times of the sheet's job, its layers and its paints, and the drop's
# and the Shaded changes' times to the sheet's paint are printed as notes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-shaded-assembly-reported-test.sh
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
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-1786/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = d97db1a4 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1786)"
  echo "PASS: UI shaded assembly sheet kept responsive (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-shaded-assembly-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 525c7f89 ] && { design=$candidate; break; }
done < <(find "$work/reported" -type f -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design 525c7f89'
"$cli" run "$here/ui-scripts/drawing-shaded-assembly-reported.json" --open "$design" \
  --save "$work/shaded-assembly.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-shaded-assembly-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/shaded-assembly.mitcad"
for _ in $(seq 1 4500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'shaded assembly sheet driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# The times, for a reader of the output (the report: 22.5 s to open, 13 s
# for each balloon move); since mitcad#4659 also the balloon drop's and
# each Shaded change's time to the sheet's paint ("Drawing ... shown in").
grep -E "^(Computing (drawing sheet|edit_drawing_annotation|edit_drawing_view) done in|Drawing sheet drawn|Drawing sheet's shading read in a job|Drawing shaded view |Drawing shaded layers: |Drawing sheet painted |Drawing [a-z_ ]+ shown in [0-9]+ ms|Drawing balloon 4 drag preview: |UI not responding|UI responding again)" \
  "$UI_LOG" | sed 's/^/note: /' | head -80
ui_expect_log 'Drawing shaded layers: 2 reused, 0 painting' 'the two shaded views painted into their layers'
ui_expect_log 'Drawing balloon drop shown in ' "the balloon drop's time to the sheet's paint"
ui_expect_log 'Drawing edit_drawing_view shown in ' "the Shaded change's time to the sheet's paint"
ui_expect_log 'TestDriver: done' 'a balloon move and a style change reuse the unchanged shaded views'
ui_finish "UI shaded assembly sheet kept responsive"
