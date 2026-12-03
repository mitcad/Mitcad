#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/ViewGhosts.hpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/OcctViewer.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/joint-coincident.mitcad-ui tools/ui-scripts/joint-coincident.json
# Joint's origin B beside origin A's occurrence (mitcad#3033, GitHub
# mitcad/Mitcad#1039) through the real UI, the input script
# tools/ui-scripts/joint-coincident.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/joint-coincident.json): two occurrences of one
# bar at the same place are joined edge to edge, origin B picked again
# after a good preview is offered nothing of origin A's bar and takes a
# corner of the other, origin A activated again is offered its own bar,
# and two plates side by side in one sub-assembly are joined.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-coincident-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-joint-coincident.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-coincident.mitcad-ui
"$cli" run "$here/ui-scripts/joint-coincident.json" --save "$work/joint-coincident.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/joint-coincident.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'joint coincident driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Joint Origin B: 1 vertex' 'origin B picked again takes a corner of the other bar'
ui_expect_log 'Added joint' 'the joints added'
ui_expect_log 'TestDriver: done' 'origin B beside origin A on coincident occurrences'
ui_finish 'UI joint origin B beside origin A'
