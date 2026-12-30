#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp tools/cli
# check-all sources: tools/ui-scripts/sketch-open-ends.json tools/ui-scripts/sketch-open-ends-other.json
# check-all sources: tools/ui-scripts/sketch-open-ends-windows.mitcad-ui
# The Sketch Palette's Open Ends is one saved choice for every document
# window (mitcad#6296, GitHub mitcad/Mitcad#1893), one start (Floating) on an
# untouched settings profile (sketch-open-ends-windows.mitcad-ui): with
# nothing saved a sketch opens with the box unchecked; checked, a second
# design window's sketch opens with it checked, its marks drawn and counted;
# a change in either window is followed by the other; Unconstrained still
# starts off at each edit. The next edit and the next start, in both
# layouts, are tools/ui-sketch-open-ends-test.sh's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-open-ends-windows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-open-ends-windows.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-open-ends.json" --save "$work/open-ends.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-open-ends-other.json" --save "$work/other.mitcad" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-open-ends-windows.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/open-ends.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch open ends windows driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Sketch Sketch1 opens with Show open ends off' 'nothing saved: a sketch opens with Open Ends unchecked'
ui_expect_log 'Sketch Sketch1 opens with Show open ends on' 'a second design window opens with it checked'
ui_expect_log 'TestDriver: done' 'two windows agree after a change in either; Unconstrained starts off at each edit'
ui_finish 'UI sketch open ends windows'
