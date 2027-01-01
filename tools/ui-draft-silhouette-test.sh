#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/DraftAnalysis.cpp app/commands/SilhouetteCurveCommand.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowActivate.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/document/draft_silhouette.rs core/model-api/src/draft_silhouette.rs tools/cli
# check-all sources: tools/ui-scripts/draft-silhouette.mitcad-ui tools/ui-scripts/draft-silhouette.json
# Silhouette Curve opened by Draft Analysis' OK (mitcad#8108) through the real
# UI, the shared input script tools/ui-scripts/draft-silhouette.mitcad-ui on a
# lying cylinder in a turned component that mitcad-cli makes
# (tools/ui-scripts/draft-silhouette.json), in the Floating and the Docked
# layout: the curve's panel with the analyzed body and the pull, canceled with
# the analysis kept, then kept at 3 degrees along the flipped pull.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-draft-silhouette-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-draft-silhouette.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/draft-silhouette.mitcad-ui
"$cli" run "$here/ui-scripts/draft-silhouette.json" --save "$work/draft-silhouette.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the script on a fresh copy of the design.
run_layout() {
  cp "$work/draft-silhouette.mitcad" "$work/draft-silhouette-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/draft-silhouette-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "draft-silhouette driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Command Silhouette Curve cancelled' "the curve canceled, the analysis kept ($1)"
  ui_expect_log 'Added silhouette curve on 1 face(s) or bod(ies), draft angle 3 deg, flipped' \
    "the curve along the analysis' flipped pull at 3 degrees ($1)"
  ui_expect_log 'TestDriver: done' "Silhouette Curve from Draft Analysis: every step of the script ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI draft-silhouette'
