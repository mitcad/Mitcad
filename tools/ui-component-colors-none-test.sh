#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp
# check-all sources: app/framework/Theme.cpp app/framework/Theme.hpp app/view/ComponentColorsPreference.cpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/component-colors-none.mitcad-ui tools/ui-scripts/browser-component-colors.json
# Preferences › Display › Component colors › None (mitcad#4122, GitHub
# mitcad/Mitcad#1387) through the real UI, the input script
# tools/ui-scripts/component-colors-none.mitcad-ui, on the design of
# tools/ui-browser-component-colors-test.sh (made by mitcad-cli from
# tools/ui-scripts/browser-component-colors.json): with None, the Browser
# logs no color on its rows and the timeline none on its bands, the
# swatches are disabled and "none" is saved; Restore Defaults gives Default
# and the colors come back. In the Docked and the Floating layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-component-colors-none-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-component-colors-none.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/component-colors-none.mitcad-ui
"$cli" run "$here/ui-scripts/browser-component-colors.json" --save "$work/component-colors-none.mitcad" || exit 1
ui_start_display

# run_layout <name> <chrome>: the script in one layout.
run_layout() {
  mkdir -p "$work/$1"
  export MITCAD_TEST_WORK=$work/$1
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/component-colors-none.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "component colors none driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Timeline component colors: Bolt none, Plate none' "no band colors with None ($1)"
  ui_expect_log 'Browser colors: Root none, ' "no bar colors with None ($1)"
  ui_expect_log 'TestDriver: done' "component colors None ($1)"
}

run_layout docked docked
run_layout floating floating
ui_finish 'UI component colors None'
