#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Pictures of a reported STL file as a mesh and converted to a solid
# (mitcad#3218, GitHub mitcad/Mitcad#855): a one-off visual check, not a
# recurring test (its name is not ui-*-test.sh, so no check picks it up).
# The file is the report's attachment in the private test files
# (MITCAD_MITCAD_REPORTED, github-855/, a zip of one STL file; never
# committed), copied out as <dir>/reported.stl. The steps
# tools/ui-scripts/mesh-reported-look.mitcad-ui insert it with Solid >
# Insert > Insert Mesh once as a mesh body and once, in a
# new design, with Convert to solid on, and save the pictures it lists in
# <dir>, with the app's log (mesh-reported-look.log). Skipped without the
# file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mesh-reported-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
zip=$(ls "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-855/*.zip 2> /dev/null | head -1)
if [ -z "$zip" ] || ! command -v unzip > /dev/null; then
  echo "skip: the reported file of the private test files (MITCAD_MITCAD_REPORTED/github-855) or unzip is not here"
  exit 0
fi
. "$here/ui-test-lib.sh"
DIR=${1:?usage: tools/ui-mesh-reported-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
trap '[ -n "${UI_LOG:-}" ] && cp -f "$UI_LOG" "$DIR/mesh-reported-look.log" 2> /dev/null; ui_cleanup' EXIT
# The STL under a plain name in the pictures' folder: the run writes
# nothing next to the private test files.
unzip -p "$zip" '*.stl' > "$DIR/reported.stl" && [ -s "$DIR/reported.stl" ] ||
  { echo "FAIL: no STL file in the reported zip" >&2; exit 1; }
# A fresh, empty design (its root component active) for the first insert.
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
echo '[{"comment": "An empty design for the inserted mesh."}]' > "$DIR/empty.json"
"$cli" run "$DIR/empty.json" --save "$DIR/design.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log" >&2; exit 1; }
export MITCAD_TEST_WORK=$DIR MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/mesh-reported-look.mitcad-ui
ui_start_display
UI_WINDOW_WAIT=60 ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$DIR/design.mitcad"
for _ in $(seq 1 9000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'mesh reported look driver timed out'; exit 1; }
wait "$UI_RUNNER" || {
  # A refused conversion names its reason before the log's end.
  grep -E '^Insert Mesh (converted|did not convert)' "$UI_LOG" >&2
  tail -n 60 "$UI_LOG" >&2
  exit 1
}
ui_expect_log 'TestDriver: done' 'the pictures were taken'
grep -E '^View mesh shading |^View mesh body |^Imported reported|^Insert Mesh (converted|: )' "$UI_LOG"
for picture in "$DIR"/mesh-*.png "$DIR"/solid-*.png; do
  echo "ok   $picture"
done
