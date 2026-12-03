#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/commands/ProfilePicks.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionAuto.cpp core/sketch/src/outlines.rs
# check-all sources: core/sketch/src/regions.rs core/model-api/src/lib.rs
# check-all sources: core/model/src/features/extrude.rs geometry/src/boolean.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-cut-intersect.mitcad-ui
# check-all sources: tools/ui-scripts/extrude-cut-intersect.json
# Extrude's Cut and Intersect through the real panel (mitcad#2903, GitHub
# mitcad/Mitcad#908), the input script
# tools/ui-scripts/extrude-cut-intersect.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/extrude-cut-intersect.json): a block
# and on its top face a sketch made with the face's outline and a circle
# inside the face. Extrude starts with the disc; 25 mm into the block Cut
# previews and commits the block with a through hole, Intersect the
# cylinder alone, and each reopened feature shows the operation it was made
# with.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-cut-intersect-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extrude-cut-intersect.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-cut-intersect.mitcad-ui
"$cli" run "$here/ui-scripts/extrude-cut-intersect.json" --save "$work/extrude-cut-intersect.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/extrude-cut-intersect.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'extrude cut and intersect driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Extrude: Operation = Intersect' 'Intersect chosen in the panel'
ui_expect_log 'Added extrude (Cut)' 'the Cut committed'
ui_expect_log 'Added extrude (Intersect)' 'the Intersect committed'
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish 'UI Extrude Cut and Intersect through the panel'
