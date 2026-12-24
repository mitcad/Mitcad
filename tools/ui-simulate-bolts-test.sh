#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: app/resources/layout/default.json tools/libraries/make-fastener-library.py
# check-all sources: core/model/src/simulation core/model/src/document/simulation_bolt_finder.rs
# check-all sources: core/model-api/src/simulation.rs tools/cli
# The Simulate workspace's Find Bolts (mitcad#3355, app/COMMANDS.md "The Simulate
# workspace: Find Bolts"), the input script tools/ui-scripts/simulate-bolts.mitcad-ui
# on two plates with a clearance hole and a library screw through them
# (tools/ui-scripts/simulate-bolts.json, its screw from a fastener library of
# one size that the generator makes here, as cli.library does): New Study of
# the three bodies; Find Bolts proposes the screw as Bolt1 with its size
# M5x20; Bolt1 opened in its panel and kept by OK stays the found bolt;
# suppressed from its menu, back on Undo. Needs Python and git.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-bolts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
PYTHON=${PYTHON:-python3}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-bolts.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bolts.mitcad-ui
# The library in the test's own folders: no network, no user settings.
export MITCAD_LIBRARIES_DIR=$WORK/libraries
export GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
: > "$GIT_CONFIG_GLOBAL"
"$PYTHON" "$ROOT/tools/libraries/make-fastener-library.py" --cli "$CLI" --out "$WORK/mitcad-parts" --sizes M5 \
  --standards iso4762 --version 1.0.0 --commit --no-render > "$WORK/library.log" 2>&1 ||
  { cat "$WORK/library.log"; ui_fail "the fastener library"; exit 1; }
"$CLI" library fetch "$WORK/mitcad-parts" >> "$WORK/library.log" 2>&1 ||
  { cat "$WORK/library.log"; ui_fail "mitcad-cli library fetch"; exit 1; }
sed "s|@LIBRARY@|$WORK/mitcad-parts|" "$here/ui-scripts/simulate-bolts.json" > "$WORK/simulate-bolts.json"
"$CLI" run "$WORK/simulate-bolts.json" --save "$WORK/simulate-bolts.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-bolts.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate bolts driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a study of two plates and a library screw, Find Bolts, the bolt's panel and its Browser row"

# What Find Bolts said.
grep -qE '^Simulation bolts of Static1: 1 found \[Bolt1 M5x20\]$' "$UI_LOG" ||
  ui_fail "the library screw was not proposed as a bolt with its size"
echo "ok   the library screw through two plates proposed as Bolt1, M5x20"
ui_finish "UI Simulate: Find Bolts"
