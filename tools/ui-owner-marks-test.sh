#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/Selection.cpp core/model core/model-commands core/model-leaves core/model-cam core/model-api tools/cli
# What is picked in the view marks its owners' rows in the browser and its
# feature in the timeline, without selecting them (mitcad#1704), and the
# folders on the way to them, also in a placed component (mitcad#1792): the shared
# script tools/ui-scripts/owner-marks.mitcad-ui in the Docked layout, then
# in the Floating one (its Rows background); and the walls of a sheet metal
# body, each of which marks the feature that made it (mitcad#7818):
# tools/ui-scripts/owner-marks-sheet.mitcad-ui. Qt's GTK platform theme gives
# the script's dark theme: the generic one has no dark scheme.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-owner-marks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_WORK=$work
# The scripts read no place of a plane, an axis or a point.
export MITCAD_LOG_DATUM_PLACES=0 MITCAD_TEST_STEP_MS=10
for design in owner-marks owner-marks-sheet; do
  "$cli" run "$here/ui-scripts/$design.json" --save "$work/$design.mitcad" || exit 1
done
ui_start_display
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  for design in owner-marks owner-marks-sheet; do
    echo "--- $chrome $design"
    export MITCAD_TEST_INPUT=$here/ui-scripts/$design.mitcad-ui
    # Every step of the sheet's script waits for what it asks, and it clicks
    # these walls alone (mitcad#8044: with the driver's default pauses, and the
    # places of every face, edge and vertex searched, it added about 20 s).
    if [ "$design" = owner-marks-sheet ]; then
      export MITCAD_TEST_SETTLE_MS=60
      export MITCAD_LOG_PICKS_ONLY='^Pick face F(3[.]b0/F3:sheet_side0[(]F([4567]:sheet_curve[(]|2:sheet_curve[(]c1[[]c4,c2[]])|11[.]b0/F12:sheet_bend_side0[(]F15:)'
    else
      unset MITCAD_TEST_SETTLE_MS MITCAD_LOG_PICKS_ONLY
    fi
    ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/$design.mitcad"
    for _ in $(seq 1 1500); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$design driver timed out ($chrome)"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
    ui_expect_log 'TestDriver: done' "$design: what is picked marks its owners and its feature ($chrome)"
  done
done
ui_finish 'UI owner marks of the view selection'
