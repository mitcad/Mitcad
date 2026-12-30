#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/PropertiesReport.cpp app/framework/Application.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/properties-window-units.mitcad-ui tools/ui-scripts/properties-window.json tools/ui-step-times.awk
# The Properties window's Mass and Density choices (mitcad#7415) through the
# real UI at Text size 200 %, the input script
# tools/ui-scripts/properties-window-units.mitcad-ui on the design of
# tools/ui-scripts/properties-window.json: readable at the least width,
# chosen with the keyboard and left alone by the wheel, in the Floating
# layout, and in the Docked one as ui-properties-window-units-docked. Beside
# tools/ui-properties-window-test.sh, whose time these steps made 24 s
# instead of 15 s (mitcad#7550). The steps' times are printed for that
# ticket.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-properties-window-units-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-properties-window-units.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_TIMES=1
export MITCAD_TEST_INPUT=$here/ui-scripts/properties-window-units.mitcad-ui
"$cli" run "$here/ui-scripts/properties-window.json" --save "$work/properties-window.mitcad" || exit 1
ui_start_display
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[appearance]\ntextSize=200\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/properties-window.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Mass and Density driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Mass and Density at larger text ($layout)"
  awk -f "$here/ui-step-times.awk" "$UI_LOG"
done
ui_finish 'UI Properties window units'
