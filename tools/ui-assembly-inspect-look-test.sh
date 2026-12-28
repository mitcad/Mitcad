#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/RibbonFit.cpp app/framework/RibbonLabels.cpp
# check-all sources: app/resources/layout/default.json tools/ui-scripts/assembly-inspect.json
# check-all sources: tools/ui-scripts/assembly-inspect-look.mitcad-ui
# How the Assembly tab looks with its Inspect group (mitcad#7585), Docked and
# Floating, light and dark, in a 1024 px wide window and in a wide one, the
# Inspect menu open. The steps of
# tools/ui-scripts/assembly-inspect-look.mitcad-ui on the assembly of
# tools/ui-scripts/assembly-inspect.json, one app start a layout. The
# pictures, for people to look at, stay in the work folder
# (build/ui-assembly-inspect-look/<layout>-look-<theme>-<1024|wide>.png,
# written again by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-assembly-inspect-look-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-assembly-inspect-look
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/ui-assembly-inspect-look.mitcad
"$cli" run "$here/ui-scripts/assembly-inspect.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the block on the plate"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/assembly-inspect-look.mitcad-ui
# Qt's GTK platform theme gives the palettes: the generic one has no dark
# scheme and ignores the steps' color-scheme.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
ui_start_display
for chrome in docked floating; do
  echo "--- $chrome"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$file"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($chrome)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the tab in both themes and widths ($chrome)"
  for picture in look-light-1024.png look-light-wide.png look-dark-1024.png look-dark-wide.png; do
    [ -s "$work/$picture" ] || ui_fail "no picture $picture ($chrome)"
    cp "$work/$picture" "$work/$chrome-$picture"
  done
done
echo "ok   pictures: $work/docked-look-*.png, $work/floating-look-*.png"
ui_finish 'UI Assembly tab Inspect look test'
