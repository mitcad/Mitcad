#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/HiddenEdgeLines.cpp app/view/AnchoredDashes.cpp app/OcctViewer.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/view-hidden-dashes.mitcad-ui
# Anchored hidden-edge dashes (mitcad#2732, follow-up of mitcad#2661)
# through the real UI, the shared input script
# tools/ui-scripts/view-hidden-dashes.mitcad-ui (also run by the Windows and
# macOS tests) on a box with a hole and the same in a turned component
# (tools/ui-scripts/view-hidden-dashes.json): a pan and an orbit lay no
# dashes again in either hidden-edge style, and a zoom does.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-hidden-dashes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-view-hidden-dashes.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/view-hidden-dashes.mitcad-ui
"$cli" run "$here/ui-scripts/view-hidden-dashes.json" --save "$work/boxes.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/boxes.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hidden dashes driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'a pan and an orbit keep the hidden-edge dashes, a zoom lays them again'
ui_finish 'UI anchored hidden-edge dashes (mitcad#2732)'
