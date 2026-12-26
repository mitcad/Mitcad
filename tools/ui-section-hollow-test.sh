#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSection.cpp app/framework/SectionWorker.cpp app/framework/SectionPreview.cpp
# check-all sources: app/commands/InspectCommands.cpp core/cpp/bridge/analysis.cpp core/model/src/document/analyses.rs
# check-all sources: geometry/analysis/src/section.cpp geometry/analysis/src/left_beyond.cpp
# check-all sources: tools/cli tools/ui-scripts/section-hollow.mitcad-ui tools/ui-scripts/section-hollow.json
# Hollow bodies cut by Section Analysis at the origin's YZ plane with Flip
# both ways (mitcad#6830), through the real UI: the shared input script
# tools/ui-scripts/section-hollow.mitcad-ui (also run by
# tools/ui-windows-section-hollow-test.ps1) on a design that mitcad-cli
# makes (tools/ui-scripts/section-hollow.json): a closed hollow box and an
# open cup, both placed by a Move. The shapes the view draws are halved,
# each Flip shows the other halves, and a body moved while the section is
# shown is cut where it is then. The design stays in the work folder
# (build/ui-section-hollow, overwritten by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-hollow-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-section-hollow
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/hollow.mitcad
"$cli" run "$here/ui-scripts/section-hollow.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the hollow bodies"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/section-hollow.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'section hollow driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'hollow bodies halved at the YZ plane, Flip both ways'
ui_finish 'UI section hollow'
