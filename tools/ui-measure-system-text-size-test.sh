#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/ResultRows.cpp app/framework/ResultRows.hpp
# check-all sources: app/framework/UiSizes.cpp app/framework/UiSizes.hpp app/main.cpp
# check-all sources: tools/ui-scripts/measure-system-text-size.mitcad-ui tools/cli/tests/measure_planar.json
# Measure's panel at a system text size of 175 % (mitcad#2956, GitHub
# mitcad/Mitcad#960: with Windows' Text size at 175 % the Selection Filter,
# the selection buttons and the values under their names were cut in
# height). MITCAD_TEST_SYSTEM_TEXT_SIZE=175 makes the application font 175 %
# larger before Text size, as the system's setting does, while Text size and
# Icon size stay 100 %. Through the input script
# tools/ui-scripts/measure-system-text-size.mitcad-ui, in the Floating and
# then the Docked layout: two separated parallel planar faces measured, the
# filter, both selections and every result row whole, a value that does not
# fit beside its name under it in a row as high as both lines. The normal
# text size is tools/ui-measure-test.sh's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-system-text-size-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the screenshots, written again by each run.
work=$root/build/ui-measure-system-text-size
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
export MITCAD_TEST_WORK=$work MITCAD_TEST_SYSTEM_TEXT_SIZE=175
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-system-text-size.mitcad-ui
"$cli" run "$here/cli/tests/measure_planar.json" --save "$work/stack.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
for layout in floating docked; do
  export MITCAD_TEST_LAYOUT=$layout
  echo "--- $layout, system text size 175%"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/stack.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$layout: the Measure driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$layout: the Measure driver failed: $(grep -E 'TestDriver|^Panel Measure (inputs|result: |result heights )' "$UI_LOG" | tail -16)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the filter, both selections and every result row whole at 175%"
  grep -E '^Application font: |^Panel Measure (inputs|result: )' "$UI_LOG" | tail -3 | sed 's/^/     /'
done

ui_finish 'UI Measure at a system text size of 175%'
