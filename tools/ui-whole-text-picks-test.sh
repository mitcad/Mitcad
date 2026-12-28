#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/TextProfiles.cpp app/framework/TextProfiles.hpp app/framework/CommandSession.cpp
# check-all sources: app/commands/ProfilePicks.cpp app/commands/ExtrudeCommands.cpp app/commands/EmbossCommands.cpp
# check-all sources: app/commands/SupportRegionsCommands.cpp
# check-all sources: app/browser/ParametersDialog.cpp app/framework/ParameterUnits.cpp app/framework/ParameterField.cpp
# check-all sources: tools/ui-scripts/whole-text-picks.mitcad-ui tools/ui-scripts/whole-text-picks.json app/framework/TestDriver.cpp tools/cli
# A sketch text whose letters are all picked is one profile that follows the
# text (mitcad#7368), through the real UI in the Floating and the Docked
# layout, on a design that mitcad-cli makes
# (tools/ui-scripts/whole-text-picks.json): Extrude's start, a letter
# clicked out and in, a frame around a part and around the whole text, a
# frame in Support Regions (mitcad#7533),
# Emboss's start, and the text parameter changed in Edit Parameters, whose
# empty Expression shows how a text is written. The steps are
# tools/ui-scripts/whole-text-picks.mitcad-ui. The design stays in
# build/ui-whole-text-picks${UI_PASS_SUFFIX-}, overwritten by the next run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-whole-text-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-whole-text-picks${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/whole-text-picks.mitcad-ui
"$cli" run "$here/ui-scripts/whole-text-picks.json" --save "$work/text.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/text.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the whole text picks driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the whole text picks driver failed ($layout): $(grep -E 'TestDriver|Profiles: ' "$UI_LOG" | tail -12)"
  UI_RUNNER=""
  ui_expect_log 'Extrude Profiles: every letter of a text picked, taken as the text' \
    "the text whole again by a click and by a frame ($layout)"
  ui_expect_log 'TestDriver: done' "Extrude and Emboss follow the text ($layout)"
done
ui_finish 'UI whole text picks'
