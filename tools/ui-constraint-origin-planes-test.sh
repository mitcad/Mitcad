#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/Command.hpp app/framework/CommandItemText.cpp app/MainWindowActivate.cpp
# check-all sources: app/browser/ComponentOrigin.cpp app/browser/BrowserPanel.cpp app/MainWindow.cpp tools/cli
# check-all sources: core/model/src/constraints.rs core/model/src/joints.rs
# check-all sources: tools/ui-scripts/constraint-origin-planes.mitcad-ui tools/ui-scripts/constraint-origin-planes.json
# Constraints and joints between origin planes (mitcad#6000) through the
# real UI, the input script tools/ui-scripts/constraint-origin-planes.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/constraint-origin-planes.json: A:1 and a grounded B:1 at
# different places and turns, Root active), in the Floating and the Docked
# layout: Joint Origin still refuses another component's origin; Constraint
# with Type Automatic aligns A:1's YZ with B:1's YZ, both picked from their
# Origin folders in the Browser, and A:1's YZ 15 mm off the assembly's own
# YZ; Joint takes the same picks; with B active, Root's Origin rows are
# selectable while Constraint's geometry takes picks.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-constraint-origin-planes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-constraint-origin-planes.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/constraint-origin-planes.mitcad-ui
"$cli" run "$here/ui-scripts/constraint-origin-planes.json" --save "$work/constraint-origin-planes.mitcad" \
  > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run constraint-origin-planes.json failed"; exit 1; }
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/constraint-origin-planes.mitcad" "$work/constraint-origin-planes-$1.mitcad"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$1" --open "$work/constraint-origin-planes-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "constraint origin planes driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'not taken: The origin of A:1 is that component' "Joint Origin refuses A:1's origin ($1)"
  ui_expect_log 'Added constraint Constraint1: align placed, moved O1' "A:1's YZ aligned with another component's or the assembly's YZ ($1)"
  ui_expect_log 'Joint Origin B: 1 plane' "Joint takes B:1's YZ as Origin B ($1)"
  ui_expect_log 'Browser root origin rows: selectable for the input' "Root's origin selectable for Constraint with B active ($1)"
  ui_expect_log 'TestDriver: done' "origin planes as the sides of constraints and joints ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI constraint origin planes'
