#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/ViewGhosts.hpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/OcctViewer.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/constraint-coincident.mitcad-ui tools/ui-scripts/joint-coincident.json
# As-Built Joint's component B and Constraint's and Constraint Set's
# geometry 2 beside the first pick's occurrence (mitcad#3067) through the
# real UI, the input script tools/ui-scripts/constraint-coincident.mitcad-ui
# on the design of tools/ui-scripts/joint-coincident.json that mitcad-cli
# makes: two occurrences of one bar at the same place are joined with
# As-Built Joint and constrained with Constraint by a pick on each, and the
# second pick, activated again, is offered nothing of the first pick's bar;
# a Constraint Set row the same.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-constraint-coincident-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-constraint-coincident.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/constraint-coincident.mitcad-ui
"$cli" run "$here/ui-scripts/joint-coincident.json" --save "$work/constraint-coincident.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/constraint-coincident.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'constraint coincident driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added as-built joint' 'the as-built joint added'
ui_expect_log 'Added constraint Constraint' 'the constraint added'
ui_expect_log 'Command Constraint Set cancelled' 'the constraint set row checked'
ui_expect_log 'TestDriver: done' 'second picks beside the first pick on coincident occurrences'
ui_finish 'UI as-built joint and constraint beside the first pick'
