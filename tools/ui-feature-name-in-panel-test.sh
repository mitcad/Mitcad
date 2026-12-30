#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/FeatureName.hpp app/framework/FeatureNameField.cpp app/framework/FeatureNameField.hpp
# check-all sources: app/framework/CommandSessionName.cpp app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanelHeader.cpp app/framework/CommandPresenter.hpp
# check-all sources: app/MainWindow.cpp app/MainWindowSketchName.cpp app/MainWindowSketchCancel.cpp
# check-all sources: app/sketch/SketchPalette.cpp core/model-api/src/default_feature_name.rs core/model/src/document/default_names.rs
# check-all sources: tools/cli tools/ui-scripts/feature-name-in-panel.mitcad-ui tools/ui-scripts/feature-name-in-panel.json
# A feature named in its command's panel and a sketch in the Sketch Palette
# (mitcad#6699, GitHub mitcad/Mitcad#1925) through the real UI: the input
# script tools/ui-scripts/feature-name-in-panel.mitcad-ui on the design that
# mitcad-cli makes from tools/ui-scripts/feature-name-in-panel.json. An
# Extrude named as it is made, renamed by its edit, kept by Cancel, and its
# default name back from an emptied field; no field in Measure's panel; a new
# sketch named in the palette, kept by Cancel Sketch, renamed by Finish
# Sketch; each name on the timeline, in the Browser and one undo step.
# In the Floating layout, and in the Docked layout at a system text size of
# 150 %. The Browser lists the features here (Show used sketches under their
# features), so that an Extrude's row is there to check.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-feature-name-in-panel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-feature-name-in-panel${UI_PASS_SUFFIX-}
mkdir -p "$work/floating" "$work/docked" "$UI_CONFIG/Mitcad"
export MITCAD_TEST_INPUT=$here/ui-scripts/feature-name-in-panel.mitcad-ui
printf '\n[browser]\nconsumeSketches=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout: features and sketches named in their panels"
  export MITCAD_TEST_WORK=$work/$layout
  # Without the design locks of a run stopped while its design was open (mitcad#6030).
  ui_clear_design_locks "$MITCAD_TEST_WORK"
  [ "$layout" = docked ] && export MITCAD_TEST_SYSTEM_TEXT_SIZE=150
  "$cli" run "$here/ui-scripts/feature-name-in-panel.json" --save "$MITCAD_TEST_WORK/names.mitcad" \
    > "$MITCAD_TEST_WORK/cli.log" 2>&1 || { cat "$MITCAD_TEST_WORK/cli.log"; ui_fail "$layout: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/names.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Extrude: named Main block in its panel' "$layout: an Extrude named as it is made"
  ui_expect_log 'Browser Root/Features/Main block ' "$layout: its name in the Browser"
  ui_expect_log 'Browser Root/Features/Tall block ' "$layout: its edit's name in the Browser"
  ui_expect_log 'Sketch named Base lines in its palette' "$layout: a new sketch named in the Sketch Palette"
  ui_expect_log 'Sketch named Guide lines in its palette' "$layout: a sketch renamed as it is edited"
  ui_expect_log 'TestDriver: done' "$layout: every name on the timeline, one undo step each, Cancel keeps them"
done
ui_finish 'UI feature name in its panel'
