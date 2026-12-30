#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs
# check-all sources: core/model-api/src/simulation.rs core/fea tools/cli
# The Simulate workspace's beams and shells (mitcad#3280, app/COMMANDS.md "The
# Simulate workspace: beams and shells"), the input script
# tools/ui-scripts/simulate-beam.mitcad-ui on a 300 mm column
# (tools/ui-scripts/simulate-beam.json): New Study of the column; Beam or
# Shell makes it a beam; Fixed on its top face and Gravity; Study Material;
# Check ready; Solve (the beam model); Results kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-beam-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-beam.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-beam.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-beam.json" --save "$WORK/simulate-beam.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-beam.mitcad"
for _ in $(seq 1 2400); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate beam driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a study of a column made a beam, fixed, under gravity, checked, solved and read"

# What the script does not wait for (mitcad#4809): the beam's Browser row
# and its line among the glyphs.
grep -qE '^Browser simulation: Static1 \[.*, [^,]+ beam\] ready$' "$UI_LOG" ||
  ui_fail "the beam has no row under the study in the Browser"
echo "ok   the beam's row under the study in the Browser"
grep -qE '^Simulation glyphs: Static1 .*, 1 member[(]s[)]$' "$UI_LOG" ||
  ui_fail "the beam's line is not among the study's glyphs"
echo "ok   the beam's line among the study's glyphs"
ui_finish "UI Simulate: beams and shells"
