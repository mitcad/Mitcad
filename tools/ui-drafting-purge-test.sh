#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_purge.rs core/drafting/src/command core/drafting/src/purge.rs core/drafting/src/audit.rs core/drafting/src/overkill.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-purge.mitcad-ui tools/ui-scripts/drafting-purge.json
# Purge, Audit and Overkill of 2D drafting (mitcad#4757) through the real
# UI, the shared input script tools/ui-scripts/drafting-purge.mitcad-ui
# (also run by tools/ui-windows-drafting-purge-test.ps1 and
# tools/ui-macos-drafting-purge-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-purge.json: Drawing1 with an unused
# layer and two overlapping lines on its sheet): Purge removes the layer,
# Audit checks the drawing and changes nothing, Overkill combines the
# lines, each with its report over the command line.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-purge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-purge.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-purge.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-purge.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting purge driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Panel Drafting result values: Purged = 1, Layers = 1' "Purge's report shown over the command line"
ui_expect_log '"undo":"Purge in the paper space of Sheet1 of Drawing1"' 'Purge removed the unused layer as one undo step'
ui_expect_log 'Panel Drafting result values: Defects found = ' "Audit's report shown"
ui_expect_log 'Panel Drafting result values: Entities erased = 1, Duplicates = 0, Overlaps combined = 1' 'Overkill combined the overlapping lines'
ui_expect_log 'TestDriver: model text entity.end = [400,40]' 'the line kept reaches over both'
ui_expect_log 'TestDriver: done' 'purged, audited and overkilled'
ui_finish 'UI drafting purge'
