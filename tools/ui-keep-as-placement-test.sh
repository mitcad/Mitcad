#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model/src/document/fold_move.rs core/model-api/src/components.rs
# check-all sources: tools/ui-scripts/keep-as-placement.mitcad-ui tools/ui-scripts/keep-as-placement.json
# check-all sources: tools/ui-scripts/keep-as-placement-check.json
# Keep as Placement on a Move of components in the timeline (mitcad#6688)
# through the real UI: the input script
# tools/ui-scripts/keep-as-placement.mitcad-ui on the design mitcad-cli
# makes from tools/ui-scripts/keep-as-placement.json, in the Docked and the
# Floating layout (the timeline is another widget's child in each). A
# component turned 180 degrees about Z keeps its place without the Move, in
# one undo step; a component another Move moves too is refused by name; a
# suppressed Move does not offer it. mitcad-cli opens the saved design
# (tools/ui-scripts/keep-as-placement-check.json): no Move1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-keep-as-placement-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-keep-as-placement.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/keep-as-placement.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  echo "--- The $chrome layout"
  design=$work/$chrome.mitcad
  "$cli" run "$here/ui-scripts/keep-as-placement.json" --save "$design" \
    > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$chrome" --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "keep as placement, $chrome: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Keep as Placement of Move1: done' "Move1 kept as the placement"
  ui_expect_log 'Keep as Placement of Move2 refused: ' "Move2 refused by name"
  ui_expect_log 'TestDriver: done' "the $chrome layout"
  "$cli" run "$here/ui-scripts/keep-as-placement-check.json" --open "$design" \
    > "$work/check.log" 2>&1 || { cat "$work/check.log"; ui_fail "the saved design"; exit 1; }
  echo "ok   saved without Move1"
done
ui_finish 'UI Keep as Placement on a Move of components'
