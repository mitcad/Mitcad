#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/DraftAnalysis.cpp app/commands/DraftAnalysis.hpp app/commands/InspectCommands.cpp
# check-all sources: app/commands/PrintAnalysis.cpp app/commands/PrintAnalysis.hpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp app/view/DepthWrite.cpp app/view/DepthWrite.hpp app/view/BodyStencil.cpp
# check-all sources: app/OcctViewer.cpp app/framework/Theme.cpp core/model-api/src/print.rs
# check-all sources: core/model/src/document/analyses.rs core/model-leaves/src/print_analysis.rs
# check-all sources: tools/ui-scripts/draft-analysis-refine.mitcad-ui tools/ui-scripts/draft-analysis-look.mitcad-ui
# check-all sources: tools/ui-scripts/draft-analysis-look.json app/view/HiddenEdgeLines.cpp
# Draft Analysis' refinement and look (mitcad#6673, GitHub mitcad/Mitcad#1798)
# on a stepped round part like the reported comparison's, which mitcad-cli
# makes of tools/ui-scripts/draft-analysis-look.json. In the run's layout
# (Floating, Docked as ui-draft-analysis-look-docked) the first window's
# tools/ui-scripts/draft-analysis-refine.mitcad-ui chooses the refinement
# (presets, a custom one, a refused one), keeps the analysis, edits it and
# saves the design; then tools/ui-scripts/draft-analysis-look.mitcad-ui
# reads the view's pixels: the classes in their legend's colors, shaded, the
# bodies' own edges whole over them and none from behind, in the visual
# styles, on a dark and a light background. The second window, in the same
# layout, opens the saved design and reads the same: the analysis has the
# refinement it was kept with (the same triangles). Each layout's run keeps
# and opens an analysis of its own (mitcad#7613). Pictures stay in the work
# folder (build/ui-draft-analysis-look${UI_PASS_SUFFIX-}, written again by
# the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-draft-analysis-look-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-draft-analysis-look${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/draft-look.mitcad
cat "$here/ui-scripts/draft-analysis-refine.mitcad-ui" "$here/ui-scripts/draft-analysis-look.mitcad-ui" \
  > "$work/kept.mitcad-ui"
cp "$here/ui-scripts/draft-analysis-look.mitcad-ui" "$work/opened-again.mitcad-ui"
export MITCAD_TEST_WORK=$work
ui_start_display
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  "$cli" run "$here/ui-scripts/draft-analysis-look.json" --save "$file" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli: the stepped part"; exit 1; }
  drawn=()
  for start in kept opened-again; do
    echo "--- $chrome, $start"
    export MITCAD_TEST_INPUT=$work/$start.mitcad-ui
    ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$file"
    for _ in $(seq 1 900); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null &&
      { ui_fail "the draft analysis look driver timed out ($chrome, $start)"; exit 1; }
    wait "$UI_RUNNER" || {
      grep -n "TestDriver\|Draft \|Print overlay" "$UI_LOG" | tail -40 >&2
      ui_fail "the driver failed ($chrome, $start)"
      exit 1
    }
    UI_RUNNER=""
    ui_expect_log 'TestDriver: done' "the classes, their shade and the bodies' edges ($chrome, $start)"
    # The kept analysis' classes as drawn: their triangles and colors. From the
    # line's start: the driver's log repeats the script's own pattern for it.
    drawn+=("$(sed -n 's/^Print overlay: \(.*\); legend Draft1: .*/\1/p' "$UI_LOG" | tail -1)")
    for picture in draft-look-dark.png draft-look-light.png; do
      [ -s "$work/$picture" ] || ui_fail "no picture $picture ($chrome, $start)"
      cp "$work/$picture" "$work/$chrome-$start-$picture"
    done
  done
  if [ -n "${drawn[0]}" ] && [ "${drawn[0]}" = "${drawn[1]}" ]; then
    echo "ok   the saved analysis has the same triangles when opened again ($chrome): ${drawn[0]}"
  else
    ui_fail "the analysis opened again is drawn as '${drawn[1]}', not '${drawn[0]}' ($chrome)"
  fi
  if grep -q '"deviation": 0.5' "$file"; then
    echo "ok   the refinement is in the saved file ($chrome)"
  else
    ui_fail "no surface deviation in the saved analysis ($chrome)"
  fi
done
ui_finish 'UI draft analysis look test'
