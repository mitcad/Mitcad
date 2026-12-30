#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ManufacturingCheck.cpp app/commands/ManufacturingCheckCommand.cpp
# check-all sources: app/commands/ManufacturingCheckView.cpp app/MainWindowManufacturingCheck.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/NoticeLevel.cpp app/framework/Theme.cpp
# check-all sources: app/framework/ListLineLayout.cpp
# check-all sources: tools/ui-scripts/manufacturing-check.json tools/ui-scripts/manufacturing-check-look.mitcad-ui
# How Manufacturing Check's panel looks (mitcad#7292), Docked and Floating,
# light and dark: findings, no problems, a method asked for, the check at
# work, and the limits with their sources, every default whole in its empty
# field (mitcad#7516). The steps of
# tools/ui-scripts/manufacturing-check-look.mitcad-ui on the components of
# tools/ui-scripts/manufacturing-check.json, one app start a layout. The
# pictures, for people to look at, stay in the work folder
# (build/ui-manufacturing-check-look${UI_PASS_SUFFIX-}/<layout>-look-<theme>-<what>.png,
# written again by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-manufacturing-check-look-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-manufacturing-check-look${UI_PASS_SUFFIX-}
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/manufacturing-look.mitcad
"$cli" run "$here/ui-scripts/manufacturing-check.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the three components"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/manufacturing-check-look.mitcad-ui
# Long enough for a picture of the check at work.
export MITCAD_TEST_JOB_SLEEP_MS=manufacturing_check=2500
# Qt's GTK platform theme gives the palettes: the generic one has no dark
# scheme and ignores the steps' color-scheme.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
ui_start_display
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$file"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($chrome)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the panel in both themes ($chrome)"
  for theme in light dark; do
    for what in working methods findings limits; do
      picture=look-$theme-$what.png
      [ -s "$work/$picture" ] || ui_fail "no picture $picture ($chrome)"
      cp "$work/$picture" "$work/$chrome-$picture"
    done
  done
  [ -s "$work/look-dark-limits-sheet.png" ] || ui_fail "no picture of the limits of sheet metal ($chrome)"
  cp "$work/look-dark-limits-sheet.png" "$work/$chrome-look-dark-limits-sheet.png"
  echo "ok   pictures: $work/$chrome-look-*.png"
done
ui_finish 'UI manufacturing check look test'
