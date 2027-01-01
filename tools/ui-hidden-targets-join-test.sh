#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShownTargets.cpp app/commands/OperationFields.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionAuto.cpp app/framework/CommandSessionVisibility.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/InputPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/hidden-targets-join.mitcad-ui tools/ui-scripts/hidden-targets-join.json
# A Join or an Intersect without picked bodies leaves hidden bodies out
# (mitcad#8054) through the real UI: the input script
# tools/ui-scripts/hidden-targets-join.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/hidden-targets-join.json: a hidden block, a shown
# one and a rectangle across both): Extrude, Revolve, Sweep and Cylinder with
# Join, and Extrude with Intersect, change the shown block alone; with both
# hidden, Join waits until a light bulb shows one; with both shown, it makes
# one body.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hidden-targets-join-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hidden-targets-join.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/hidden-targets-join.mitcad-ui
"$cli" run "$here/ui-scripts/hidden-targets-join.json" --save "$work/hidden.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/hidden.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'a hidden body stays out of a Join and an Intersect'
ui_finish 'UI hidden bodies stay out of a Join'
