#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateMesh.cpp app/simulate/MeshingText.cpp
# check-all sources: core/tetmesh/src core/model/src/simulation/meshing.rs core/model/src/document/simulation.rs
# check-all sources: core/model/src/document/simulation_mesh.rs core/model-api/src/simulation_mesh.rs
# check-all sources: tools/ui-scripts/simulate-meshing-reported.mitcad-ui
# Generate Mesh's status line on the design of GitHub #1941 (mitcad#6747),
# when the private test files have it (MITCAD_MITCAD_REPORTED, github-1941/;
# never committed; the design, or the archive that holds it, found by its
# content id; without the folder the test exits 77, which the check counts
# as skipped, and it fails when the folder has neither):
# tools/ui-scripts/simulate-meshing-reported.mitcad-ui reads how large the
# mesh will be and what is done to its one body, and stops the meshing,
# which takes minutes.
#
# With MESHING_REPORTED_PART=whole, which
# tools/ui-simulate-meshing-reported-whole-test.sh sets (mitcad#6941), the
# meshing runs to its end instead
# (tools/ui-scripts/simulate-meshing-reported-whole.mitcad-ui), and
# tools/meshing-lines.awk reads the status line's course from the session
# log's timestamps: it prints each line with how long it stood, the time,
# the elements, the steps and the longest time one line stood unchanged,
# and fails when a percent is shown or a step from filling the volume to
# smoothing the elements was never on the line. The times are printed, not
# judged.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-meshing-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2
part=${MESHING_REPORTED_PART:-start}
case $part in
  start) script=simulate-meshing-reported limit=90 ;;
  # The script waits up to 1500 s for the mesh.
  whole) script=simulate-meshing-reported-whole limit=1680 ;;
  *) ui_fail "MESHING_REPORTED_PART is start or whole, not \"$part\""; exit 2 ;;
esac
# In the test's own cache folder, which ui_cleanup takes away.
work=$UI_CACHE/ui-simulate-meshing-reported
mkdir -p "$work/unpacked"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: in the reporter's archive (06f46c58), or filed unpacked.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-1941"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 06f46c58 ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = b5b52013 ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 06f46c58 nor the design b5b52013"
fi
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/github-1941)"
  exit 77
fi
cp "$design" "$work/reported.mitcad"

export MITCAD_TEST_WORK=$work MITCAD_SIMULATION_CACHE=$work/simulation-cache
export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/reported.mitcad"
deadline=$((SECONDS + limit * TIME_SCALE))
while kill -0 "$UI_RUNNER" 2> /dev/null && [ "$SECONDS" -lt "$deadline" ]; do
  sleep 0.2
done
# The status line's course, printed also of a run that failed.
followed=yes
if [ "$part" = whole ]; then
  session=$(grep -m 1 '^Session log: ' "$UI_LOG" 2> /dev/null | sed 's/^Session log: //')
  if [ -f "$session" ]; then
    awk -v study=Nonlinear1 -f "$here/meshing-lines.awk" "$session" || followed=no
  else
    echo "FAIL: the session log was not found"
    followed=no
  fi
fi
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the reported meshing driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the reported meshing driver failed'; exit 1; }
UI_RUNNER=""
[ "$followed" = yes ] || { ui_fail 'the status line did not follow the reported meshing to its end'; exit 1; }
if [ "$part" = whole ]; then
  ui_expect_log 'TestDriver: done' 'the reported mesh made to its end, each step of it on the status line'
  ui_finish 'UI Simulate: how far the whole reported meshing is'
else
  ui_expect_log 'TestDriver: done' "the mesh's size at once, then what is done to the body, and Cancel Solve"
  ui_finish 'UI Simulate: how far the reported meshing is'
fi
