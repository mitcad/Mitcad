#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateGlyphs.cpp app/framework/DocumentSession.cpp
# check-all sources: core/model/src/document/simulation_glyphs.rs core/model-base/src/abandon.rs
# check-all sources: core/ffi-kernel/src/kernel/abandon.rs
# check-all sources: tools/ui-scripts/simulate-glyphs-wait.mitcad-ui tools/ui-scripts/simulate-overlays.json
# The window goes on while a study's glyphs are worked out (mitcad#8221,
# GitHub #2214: New Study's OK held it while the study's bodies were
# triangulated), the input script tools/ui-scripts/simulate-glyphs-wait.mitcad-ui:
# a new study without supports triangulates nothing; OK in Fixed while its
# body's triangulation runs 12 s (MITCAD_TEST_CONTINUED_HANG) is done
# meanwhile, and the glyphs come after it. One start of the application.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-glyphs-wait-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-glyphs-wait
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-glyphs-wait.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-overlays.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
export MITCAD_TEST_CONTINUED_HANG=12
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/block.mitcad"
for _ in $(seq 1 500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the glyphs driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the glyphs driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "a study and its support made while the glyphs' body is triangulated"
ui_finish "UI Simulate: the window goes on while glyphs are worked out"
