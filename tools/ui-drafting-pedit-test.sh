#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_pedit.rs core/drafting/src/command core/drafting/src/pedit.rs core/drafting/src/grips.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-pedit.mitcad-ui tools/ui-scripts/drafting-pedit.json
# Edit Polyline and the polyline grips of 2D drafting (mitcad#5221)
# through the real UI, the shared input script
# tools/ui-scripts/drafting-pedit.mitcad-ui on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-pedit.json: Drawing1 with an open polyline in its
# model space): the polyline closed, a vertex inserted and a segment widened by
# Edit vertex with the current vertex marked, a vertex added by its grip,
# spline-fit and decurved.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-pedit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drafting-pedit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-pedit.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-pedit.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting pedit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting mark at 30,25' 'Edit vertex marked the inserted vertex'
ui_expect_log '"undo":"Edit Polyline in the model space of Drawing1"' 'Edit Polyline was one undo step'
ui_expect_log 'TestDriver: model text entity.vertices.2.start_width = 2' 'the segment after the new vertex widened'
ui_expect_log 'TestDriver: model text entity.vertices.1.at = [25,5]' 'a vertex added by its grip'
ui_expect_log 'TestDriver: done' 'closed, edited by vertex and grip'
ui_finish 'UI drafting pedit'
