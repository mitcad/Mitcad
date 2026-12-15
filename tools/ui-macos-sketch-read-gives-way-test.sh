#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DocumentSession.cpp app/framework/DocumentSession.hpp
# check-all sources: app/MainWindowJobs.cpp app/sketch app/framework/TestDriverModel.cpp
# check-all sources: app/framework/TestDriverEnvironment.cpp
# check-all sources: app/framework/TestDriverSketch.cpp core/model/src/document/plane_geometry.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-read-gives-way-macos.json
# check-all sources: tools/ui-scripts/sketch-read-gives-way-rectangle.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-read-gives-way-dimension.mitcad-ui
# Exercise the shared hold-and-cancel cases in Floating on macOS (mitcad#3871).
# Usage: tools/ui-macos-sketch-read-gives-way-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-read-gives-way-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
export MITCAD_TEST_STEP_MS=100 MITCAD_LOG_TIMING=1

work=$UI_ROOT/files
mkdir -p "$work" || exit 1
design=$work/sketch-read-gives-way.mitcad
printf '%s\n' '{"query":"plane_geometry","sketch":"F5","out_of_plane":true}' > "$work/query.json"
"$cli" run "$here/ui-scripts/sketch-read-gives-way-macos.json" --save "$design" \
  --query "$work/query.json" "$work/items.json" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; ui_fail 'could not generate the sketch fixture'; exit 1; }
python3 - "$work/items.json" <<'PY' || exit 1
import json
import sys

with open(sys.argv[1], encoding="utf-8") as result:
    items = json.load(result)
if not isinstance(items, list):
    sys.exit(f"FAIL: plane_geometry did not return a list: {items}")
outside = [item for item in items if item.get("in_plane") is False]
bodies = {item["body"] for item in outside}
vertices = sum(item["kind"] == "vertex" for item in outside)
edges = len(outside) - vertices
counts = f"{len(bodies)} bodies, {edges} edges and {vertices} vertices outside the sketch plane"
if len(bodies) < 200 or edges < 2000 or vertices < 1500 or len(outside) < 4000:
    sys.exit(f"FAIL: sketch fixture is too small: {counts}")
print(f"ok   fixture: {counts}")
PY

run_case() {
  local scenario=$1 action=$2 count
  MITCAD_TEST_INPUT=$here/ui-scripts/sketch-read-gives-way-$scenario.mitcad-ui \
    ui_run_app "$scenario" --ui=qt --no-recovery --no-mcp --chrome=floating --open "$design"
  ui_expect_log '^Computing body geometry: waits to give way$' "$scenario: the view waited for the held read"
  ui_expect_log '^Computing body geometry cancelled after ' "$scenario: the held read ended cancelled"
  ui_expect_log '^TestDriver: done' "$scenario: the UI steps completed"
  ui_expect_no_log '^TestDriver: FAIL' "$scenario: no driver failure"
  count=$(grep -c "^Added $action " "$UI_LOG_FILE")
  if [ "$count" = 1 ]; then
    ui_pass "$scenario: added once"
  else
    ui_fail "$scenario: added $count times"
  fi
  if awk '/^Computing body geometry cancelled after / { cancelled = 1 }
          /^Computing body geometry done in / { cancelled = 0 }
          /^Sketch body geometry out of the plane: / && cancelled { stale = 1 }
          END { exit stale ? 0 : 1 }' "$UI_LOG_FILE"; then
    ui_fail "$scenario: items from the cancelled read were taken"
  else
    ui_pass "$scenario: no stale items were taken"
  fi
}

run_case rectangle rectangle
run_case dimension dimension
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Floating sketch edits while a large body read gives way'
