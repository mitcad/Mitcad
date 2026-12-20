#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ComponentColors.hpp app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/resources/layout/default.json app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/component-colors-grouping.json tools/ui-scripts/component-colors-grouping.mitcad-ui
# check-all sources: tools/ui-scripts/component-colors-grouping-restart.mitcad-ui
# View › Component Colors' groupings (mitcad#5523) through the real UI, on
# a design made by mitcad-cli from
# tools/ui-scripts/component-colors-grouping.json (a body in the root, a
# subassembly placed twice at the top level holding one component twice and
# another once): the submenu's toggle on and off, each grouping's palette
# index of every shown body (tools/ui-scripts/component-colors-grouping.mitcad-ui),
# and in a second start the grouping kept
# (tools/ui-scripts/component-colors-grouping-restart.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-component-colors-grouping-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-component-colors-grouping.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/component-colors-grouping.json" --save "$work/component-colors-grouping.mitcad" || exit 1
ui_start_display

# run_start <name> <script>: one start of MitCad on the design with a script.
run_start() {
  mkdir -p "$work/$1"
  export MITCAD_TEST_WORK=$work/$1
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --open "$work/component-colors-grouping.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "component colors grouping driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

run_start groupings component-colors-grouping.mitcad-ui
ui_expect_log 'Component color groups by occurrence: ' 'every occurrence in a color of its own'
ui_expect_log 'Component color groups by top-level occurrence: ' 'a color per top-level occurrence'
ui_expect_log 'TestDriver: done' 'the groupings script'
run_start restart component-colors-grouping-restart.mitcad-ui
ui_expect_log 'Component colors on (by top-level occurrence)' 'the grouping kept over a restart'
ui_expect_log 'TestDriver: done' 'the second start'
ui_finish 'UI component colors grouping'
