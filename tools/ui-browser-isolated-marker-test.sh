#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/DocumentSnapshot.hpp app/MainWindowVisibility.cpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp core/model/src/document/display.rs tools/cli
# check-all sources: tools/ui-scripts/browser-isolated-marker.mitcad-ui tools/ui-scripts/browser-isolated-marker.json
# The Browser's isolated component marker (mitcad#3243, GitHub
# mitcad/Mitcad#826) through the real UI, the shared input script
# tools/ui-scripts/browser-isolated-marker.mitcad-ui (also run by
# tools/ui-macos-browser-isolated-marker-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/browser-isolated-marker.json): only
# the occurrences isolated themselves are marked (one of two of a
# component; a multiple selection; not a parent or a child), left of the
# eye in Classic and on Right, clear of the eye and the name; the marker
# stays while the eye or a parent hides the row, and follows Unisolate,
# Undo and Redo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-isolated-marker-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-browser-isolated-marker.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/browser-isolated-marker.json" --save "$work/browser-isolated-marker.mitcad" \
  > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-isolated-marker.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/browser-isolated-marker.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'browser isolated marker driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the isolated component marker'
ui_finish 'UI Browser isolated marker'
