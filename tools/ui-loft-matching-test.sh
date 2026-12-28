#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/SweepCommands.cpp app/commands/LoftPanelExtras.cpp
# check-all sources: app/commands/LoftEdit.cpp app/framework/Selection.cpp app/MainWindowSheet.cpp
# check-all sources: geometry/src/loft.cpp geometry/src/loft_skin.cpp geometry/src/skin.cpp
# check-all sources: core/model/src/features/loft.rs core/model/src/recompute.rs tools/cli
# check-all sources: tools/ui-scripts/loft-matching.mitcad-ui tools/ui-scripts/loft-matching.json
# Loft matching points, tangent sections, connection lines, section
# sketches and Surface Loft's Guide Type (mitcad#4669) through the real UI:
# a saved surface loft with a match of fixed points and a tangent inner
# section opens in Surface Loft and writes both again, once more with a
# section's sketch opened from the edit and finished (mitcad#6198); a new surface loft
# along a Centerline picked with Guide Type Centerline reports its
# connection lines, opens a section's sketch from the panel and comes back.
# The shared input script tools/ui-scripts/loft-matching.mitcad-ui (also run
# by tools/ui-windows-loft-matching-test.ps1 and
# tools/ui-macos-loft-matching-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/loft-matching.json).
#
# UI_CHROME=docked or floating runs it in that layout, UI_LOFT_NEW_ONLY=1 the
# script's part 2 only, the new surface loft (both: tools/
# ui-loft-matching-small-screen-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-loft-matching-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-loft-matching.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
script=$here/ui-scripts/loft-matching.mitcad-ui
if [ -n "${UI_LOFT_NEW_ONLY:-}" ]; then
  # The script without its parts 1 and 1b, from their comment to part 2's.
  sed '/^# 1[.] Loft1/,/^# 2[.] A new surface loft/{/^# 2[.] A new surface loft/!d;}' "$script" \
    > "$work/loft-matching-new.mitcad-ui"
  script=$work/loft-matching-new.mitcad-ui
  grep -q '^command surface[.]loft$' "$script" || { ui_fail 'no new surface loft in the cut script'; exit 1; }
  grep -q '^dblclick-logged ' "$script" && { ui_fail 'Loft1 is still edited in the cut script'; exit 1; }
fi
export MITCAD_TEST_INPUT=$script
design=$work/loft-matching.mitcad
"$cli" run "$here/ui-scripts/loft-matching.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp ${UI_CHROME:+"--chrome=$UI_CHROME"} --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'loft matching driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
if [ -z "${UI_LOFT_NEW_ONLY:-}" ]; then
  ui_expect_log 'Edited F6' 'the surface loft with a kept match and a tangent section edited'
  ui_expect_log 'Surface Loft back from the sketch Sketch2' 'a section sketch opened while a saved loft is edited, and back'
fi
ui_expect_log 'Surface Loft back from the sketch Sketch4' 'a section sketch opened from the panel and back'
ui_expect_log 'Added surface loft through 2 sections' 'a new surface loft along a Centerline added'
ui_expect_log 'TestDriver: done' 'matching, tangent sections, connection lines and section sketches'
ui_finish 'UI loft matching'
