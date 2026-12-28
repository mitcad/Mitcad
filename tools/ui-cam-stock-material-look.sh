#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Pictures of a setup's Stock Material and of the materials' machining values
# (mitcad#7215, app/command-notes/stock-material.md): a visual check, not a
# recurring test (its name is not ui-*-test.sh, so no check picks it up). The
# steps tools/ui-scripts/cam-stock-material-look.mitcad-ui on the design of
# the UI test (tools/ui-scripts/cam-stock-material.json), in the light and in
# the dark colour scheme (Qt's GTK platform theme), in millimeters and in
# inches. For each, as <dir>/<scheme>-<unit>-<name>.png:
#   panel, panel-differs, panel-none, panel-no-values   the setup panel From
#                       Body, with another material picked, of a body without
#                       a material and of one without cutting values
#   picker              the Stock Material picker
#   machining-not-set, machining   Material Library's Machining group
#   cutting-data        the CNC libraries' Cutting Data tab
#   simulate-titanium, simulate-cast-iron, simulate-pom   the stock at the
#                       end of Simulate
#
# What to look for: the line under Stock Material whole, its warning in the
# warning's box with its button under it and nothing cut; the picker's
# swatches and headings, the shop's list first; the Machining fields in the
# columns of Mechanical and Thermal, what applies in gray with where it is
# from, the units (m/min and mm, or ft/min and in); Cutting Data naming the
# cutting groups; in Simulate titanium, iron and plastic told from each other
# and from aluminum, the cut faces told from the uncut ones.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-stock-material-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
DIR=${1:?usage: tools/ui-cam-stock-material-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap '[ -n "${UI_LOG:-}" ] && cp -f "$UI_LOG" "$DIR/look.log" 2> /dev/null; ui_cleanup' EXIT
export MITCAD_TEST_WORK=$DIR
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-stock-material-look.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$DIR/cam-library
export MITCAD_PRINT_LIBRARY_DIR=$DIR/print-library
# The palettes of Qt's GTK platform theme: the generic one has no dark scheme
# (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
"$CLI" run "$here/ui-scripts/cam-stock-material.json" --save "$DIR/cam-stock-material.mitcad" || exit 1
ui_start_display
for scheme in light dark; do
  for unit in mm in; do
    MITCAD_TEST_COLOR_SCHEME=$scheme STOCK_LOOK=$scheme-$unit STOCK_LOOK_UNIT=$unit \
      ui_start_app --ui=qt --chrome=floating --no-mcp --no-native-dialogs --open "$DIR/cam-stock-material.mitcad"
    for _ in $(seq 1 600); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "stock material look driver timed out ($scheme, $unit)"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    ui_expect_log 'TestDriver: done' "$scheme, $unit: the pictures were taken"
  done
done
ui_finish "Stock material look pictures in $DIR"
