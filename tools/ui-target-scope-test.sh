#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/InputPicks.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionAuto.cpp
# check-all sources: app/framework/CommandItemText.cpp
# check-all sources: app/commands/CommandSupport.cpp app/commands/ExtrudeCommands.cpp app/commands/HoleCommands.cpp
# check-all sources: tools/ui-scripts/target-scope.mitcad-ui tools/ui-scripts/target-scope.json tools/cli
# check-all sources: tools/ui-scripts/target-names.mitcad-ui tools/ui-scripts/target-names.json
# An operation's target bodies in a row of their own (mitcad#3545, GitHub
# mitcad/Mitcad#1196) through the real UI: the input script
# tools/ui-scripts/target-scope.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/target-scope.json, two blocks and a rectangle across
# their tops). Extrude's Local Bodies says "All eligible bodies" while no
# body is picked, its ▸ opens its own list under it (the automatic scope,
# then the picks by name) and leaves the Profiles list closed; bodies
# picked in the view are counted and named, one is removed, the rest
# cleared back to the automatic scope; a preview's own targets, a saved
# Join's edit, Revolve's Local Bodies and Hole's Objects to Cut too. Then
# the bodies by their Browser names (mitcad#3823, GitHub
# mitcad/Mitcad#1323): tools/ui-scripts/target-names.mitcad-ui on
# tools/ui-scripts/target-names.json (the blocks master and lid in a
# component): the targets the preview chooses, also another one in place
# of one, a flip's retry, picks by hand and an edit, each row by its
# body's name in the Browser's spelling. Each run in the Floating layout
# and again in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-target-scope-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-target-scope.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
design=$work/target-scope.mitcad
"$cli" run "$here/ui-scripts/target-scope.json" --save "$design" || exit 1
names=$work/target-names.mitcad
"$cli" run "$here/ui-scripts/target-names.json" --save "$names" || exit 1

# run_script <script> <design> <chrome>: the input script on the design
# until its driver ends.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --chrome="$3" --open "$2"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1 driver timed out ($3)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

ui_start_display
for chrome in floating docked; do
  echo "--- $chrome"
  run_script target-scope.mitcad-ui "$design" "$chrome"
  ui_expect_log 'Panel Extrude picks objects shown: All eligible bodies' "the automatic scope listed ($chrome)"
  ui_expect_log 'Panel Extrude picks objects shown: 1. Body1; 2. Body2' "the picks listed by name ($chrome)"
  ui_expect_log 'TestDriver: done' "the target row's scope, picks and list ($chrome)"
  echo "--- $chrome: target names"
  run_script target-names.mitcad-ui "$names" "$chrome"
  ui_expect_log 'Panel Extrude picks objects shown: 1. master' "the automatic Join's target by name ($chrome)"
  ui_expect_log 'Panel Extrude picks objects shown: 1. lid' "another target in its place by name ($chrome)"
  ui_expect_log 'Panel Extrude picks objects shown: 1. master; 2. lid' "both automatic targets by name ($chrome)"
  ui_expect_log 'Panel Extrude picks objects shown: 1. lid; 2. master' "the picks by name, in their order ($chrome)"
  ui_expect_log 'TestDriver: done' "the targets by their Browser names ($chrome)"
done
ui_finish 'UI an operation target row shows its scope and picks'
