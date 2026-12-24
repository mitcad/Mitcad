#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverModel.cpp core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-end-picks.mitcad-ui tools/ui-scripts/sketch-offset-end-picks.json
# check-all sources: tools/ui-scripts/sketch-offset-end-picks-reported.mitcad-ui
# Symmetry and Midpoint where a line's own end lies on the computed end of a
# derived offset (mitcad#6428, GitHub mitcad/Mitcad#1896) take the line's
# end, clicked and selected first, and so does Sketch Dimension
# (mitcad#6435): the input script
# tools/ui-scripts/sketch-offset-end-picks.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-offset-end-picks.json).
# Then, when the private test files have it (MITCAD_MITCAD_REPORTED,
# github-1896/; never committed), the reported design
# (tools/ui-scripts/sketch-offset-end-picks-reported.mitcad-ui), its archive
# and design found by their content ids: Midpoint and Symmetry hold the
# ellipse's major-axis end at the middle of the construction line.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-end-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-offset-end-picks.XXXXXX")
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
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch offset end picks driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

"$cli" run "$here/ui-scripts/sketch-offset-end-picks.json" --save "$work/offset-end-picks.mitcad" || exit 1
ui_start_display

echo "--- A line's end held on the end of a spline's offset"
run_script "$here/ui-scripts/sketch-offset-end-picks.mitcad-ui" "$work/offset-end-picks.mitcad"
ui_expect_log "not the offset's p12 at the same place" "the line's own end is taken, not the offset's computed point"
ui_expect_log 'Sketch Dimension takes ' "Sketch Dimension takes the line's own end"
ui_expect_log 'TestDriver: done' 'Symmetry, Midpoint, Coincident and Sketch Dimension at the end of an offset'

reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-1896"
archive=""
for candidate in "$reported"/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 1abdf7eb ] && { archive=$candidate; break; }
done
if [ -n "$archive" ]; then
  echo "--- The reported design: an ellipse's major-axis end and a construction line"
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
  design=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = 5e8d0c4b ] && { design=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$design" ] || { ui_fail 'the reported archive holds no design 5e8d0c4b'; exit 1; }
  run_script "$here/ui-scripts/sketch-offset-end-picks-reported.mitcad-ui" "$design"
  ui_expect_log 'on p298, c288' "Midpoint holds the ellipse's point at the construction line's middle"
  ui_expect_log 'on p289, p287, p298' "Symmetry of the line's ends about the ellipse's point"
  ui_expect_log 'TestDriver: done' 'the reported ellipse'
elif [ -n "$(find "$reported" -maxdepth 1 -type f -name '*.zip' 2> /dev/null)" ]; then
  # The folder is there but not the archive: a failure, so that the test
  # cannot pass unseen when the filed archive is replaced.
  ui_fail "the test files' folder of the report holds no archive 1abdf7eb"
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1896)"
fi

ui_finish 'UI sketch constraints at the end of a derived offset'
