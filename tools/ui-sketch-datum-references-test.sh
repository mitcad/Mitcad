#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/SelectionScope.cpp app/sketch/SketchModel.cpp
# check-all sources: core/sketch/src/datum_project.rs core/model/src/document/datum_projections.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-datum-references.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-datum-references.json
# Construction planes, axes and points as sketch references (mitcad#3238,
# GitHub mitcad/Mitcad#1064) through the real UI, the input script
# tools/ui-scripts/sketch-datum-references.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-datum-references.json): Project
# takes a construction point clicked in the view and an axis clicked on its
# Browser row, Intersect with Options… (mitcad#4128) a plane crossing the
# sketch's plane, each previewed and added; a parallel plane is refused in
# words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-datum-references-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-datum-references.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-datum-references.mitcad-ui
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-datum-references.json" --save "$work/datum-references.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/datum-references.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "datum references driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Projected 1 item(s): ' 'Project takes a construction point and axis'
ui_expect_log 'Intersected 1 item(s): ' 'Intersect takes a construction plane crossing the sketch'
ui_expect_log 'TestDriver: done' 'a parallel plane is refused in words'
ui_finish 'UI sketch datum references'
