#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/webbrowser/MainWindowComponentWeb.cpp app/files/MainWindowArrivals.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/hidden_parents.rs core/model/src/document/display.rs
# check-all sources: core/model-api/src/hidden_parents.rs tools/cli
# check-all sources: tools/ui-scripts/isolated-insert.mitcad-ui tools/ui-scripts/isolated-insert-part.json
# check-all sources: tools/ui-scripts/hidden-parent-insert.json
# Content added while Isolate is on (mitcad#4050, Cloud #1527) through the
# real UI, the shared input script tools/ui-scripts/isolated-insert.mitcad-ui
# (also run by tools/ui-windows-isolated-insert-test.ps1 and
# tools/ui-macos-isolated-insert-test.sh). mitcad-cli writes the design the
# app opens (Fairlead:1 with a body, Post:1 in it) and the download, a STEP
# box. Fairlead:1 isolated and the root active, Component from Web's test
# command brings the download in as a new component of the root: it joins
# the isolation in the insert's undo step and the status bar says so; after
# OK in Move/Copy the note is said again and the new component is drawn,
# placed as its own placement in the insert's undo step (mitcad#5477).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-isolated-insert-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-isolated-insert.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The download, exported to the work folder.
sed "s|@STEP@|$work/PB300_mount.step|" "$here/ui-scripts/isolated-insert-part.json" > "$work/part.json"
"$cli" run "$work/part.json" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the download"; exit 1; }
"$cli" run "$here/ui-scripts/hidden-parent-insert.json" --save "$work/fairlead.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/isolated-insert.mitcad-ui
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_WEB_FILE=$work/PB300_mount.step
export MITCAD_WEB_DOWNLOADS_DIR=$work/downloads
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/fairlead.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "isolated insert driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Isolation joined: PB300_mount:1 (by create_component)' 'the new component joins the isolation'
ui_expect_log 'PB300_mount:1 was outside the isolation; added to it so the new component can be seen.' 'the status bar says so'
ui_expect_log 'TestDriver: done' 'inserting while Isolate is on'
ui_finish 'UI inserting while Isolate is on'
