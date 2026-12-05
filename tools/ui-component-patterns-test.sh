#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/commands/PatternOptions.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model/src/features/component_pattern.rs core/model/src/features/pattern.rs
# check-all sources: core/model/src/features/mirror.rs core/model/src/features/point_pattern.rs
# check-all sources: tools/ui-scripts/component-patterns.mitcad-ui tools/ui-scripts/component-patterns.json
# check-all sources: tools/ui-scripts/component-patterns-check.json
# Patterns of components through the real UI (mitcad#3111, mitcad#3461):
# the input script tools/ui-scripts/component-patterns.mitcad-ui on the
# design mitcad-cli makes from tools/ui-scripts/component-patterns.json.
# Rectangular Pattern with Pattern Type Components repeats a placed
# occurrence picked in the Browser; Placement Follow Pattern places a bolt
# and a washer at every hole of a hole pattern of another component, picked
# in the timeline, with OK enabled; Mirror with Type Components mirrors an
# occurrence. The saved design is opened again by mitcad-cli
# (tools/ui-scripts/component-patterns-check.json): the definitions, and
# every copy where it belongs, as occurrences of the same components.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-component-patterns-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-component-patterns.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/component-patterns.json" --save "$work/component-patterns.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/component-patterns.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/component-patterns.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "component patterns driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added rectangular pattern of 1 components' "Part:1 repeated along X"
ui_expect_log 'Rectangular Pattern: Placement = Follow Pattern' "Follow Pattern chosen"
ui_expect_log 'Added rectangular pattern of 2 components' "the bolt and the washer follow the hole pattern"
ui_expect_log 'Added mirror of 1 components' "Part:1 mirrored"
ui_expect_log 'TestDriver: done' "patterns of components"
"$cli" run "$here/ui-scripts/component-patterns-check.json" --open "$work/component-patterns.mitcad" \
  > "$work/check.log" 2>&1 || { cat "$work/check.log"; ui_fail "the saved design"; exit 1; }
echo "ok   saved: the definitions, and every copy at its place"
ui_finish 'UI patterns of components'
