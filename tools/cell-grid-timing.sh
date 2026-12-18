#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Cell Grid's ceiling timed (mitcad#4869, after mitcad#4775): a plate like
# the report's (tools/ui-scripts/cell-grid-plate.json: two field rectangles,
# a circle nested in one, a keep-out rectangle of its own sketch across
# both inner edges), hexagons of about 700 and about 1000 cells in Whole,
# Snapped and Trimmed, each case's preview, OK and Recompute All timed:
#   1. the model, by mitcad-cli (tools/ui-scripts/cell-grid-plate-timing.json
#      with --timings; the previews' remarks from --answers), with the
#      guards: a grid planned and refused by its count, one refused by the
#      field's area before planning, and a field of just under and just
#      over 200000 lattice positions;
#   2. the application on a hidden Xvfb display (MITCAD_LOG_TIMING=1,
#      tools/ui-scripts/cell-grid-plate-timing.mitcad-ui): the panel picks
#      the profiles and the keep-out profile, then the same cases are
#      edited from the timeline.
# The numbers for reference/build.md "Cell Grid" are a release build's: a debug
# build's model is several times slower.
#   UI_APP=build/rel/app/mitcad tools/cell-grid-timing.sh
# Outputs (overwritten by the next run): build/cell-grid-timing/ (or the
# folder CELL_GRID_TIMING_OUT names) cli.txt (mitcad-cli's output),
# answers.json, app.log (the application's log) and summary.txt (what is
# printed).
#
# Usage: tools/cell-grid-timing.sh [--cli-only]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
APP=1
case ${1:-} in
'') ;;
--cli-only) APP=0 ;;
*)
  echo "usage: $0 [--cli-only]" >&2
  exit 2
  ;;
esac

. "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
OUT=${CELL_GRID_TIMING_OUT:-$ROOT/build/cell-grid-timing}
mkdir -p "$OUT"
FILE=$OUT/plate.mitcad
SUMMARY=$OUT/summary.txt
: > "$SUMMARY"
say() { echo "$*" | tee -a "$SUMMARY"; }

"$CLI" run "$here/ui-scripts/cell-grid-plate.json" --save "$FILE" > "$OUT/design.txt" 2>&1 || {
  cat "$OUT/design.txt"
  ui_fail "mitcad-cli did not make the plate"
}

# 1. The model: each step's time, and the previews' remarks by step.
say "== mitcad-cli: tools/ui-scripts/cell-grid-plate-timing.json"
status=0
"$CLI" run "$here/ui-scripts/cell-grid-plate-timing.json" --open "$FILE" --timings \
  --answers "$OUT/answers.json" > "$OUT/cli.txt" 2>&1 || status=$?
grep -E '^Timing steps' "$OUT/cli.txt" | tee -a "$SUMMARY"
python3 -I -c '
import json, sys
try:
    answers = json.load(open(sys.argv[1]))
except (OSError, ValueError):
    sys.exit(0)
for i, answer in enumerate(answers):
    if isinstance(answer, dict):
        notes = answer.get("remarks") or ([answer["error"]] if answer.get("error") else [])
        if notes:
            print("steps[%d]: %s" % (i, "; ".join(str(n) for n in notes)))
' "$OUT/answers.json" | tee -a "$SUMMARY"
if [ "$status" != 0 ]; then
  say "mitcad-cli failed (exit $status):"
  tail -n 20 "$OUT/cli.txt" | tee -a "$SUMMARY"
fi
[ "$APP" = 1 ] || exit "$status"

# 2. The application: the same cases through the panel.
say "== the application: tools/ui-scripts/cell-grid-plate-timing.mitcad-ui"
export MITCAD_LOG_TIMING=1
export MITCAD_TEST_INPUT=$here/ui-scripts/cell-grid-plate-timing.mitcad-ui
export MITCAD_TEST_WORK=$OUT
export MITCAD_TEST_STEP_MS=50
trap 'cp -f "$UI_LOG" "$OUT/app.log" 2> /dev/null; ui_cleanup' EXIT
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$FILE"
for _ in $(seq 1 18000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && say "the application did not finish within an hour"
wait "$UI_RUNNER" || status=1
grep -E 'Preview Cell Grid: |Feature remark: |Recomputed [0-9]+ feature|Timing worker: |Editing F4 with|TestDriver: (done|FAIL)' \
  "$UI_LOG" | tee -a "$SUMMARY"
exit "$status"
