#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/DocumentSnapshot.hpp app/MainWindowContextMenu.cpp
# check-all sources: app/MainWindowVisibility.cpp app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/browser-isolated-body-marker.mitcad-ui
# check-all sources: tools/ui-scripts/browser-isolated-body-marker.json
# The Browser's isolated body marker (mitcad#3604, GitHub mitcad/Mitcad#1213)
# through the real UI, the shared input script
# tools/ui-scripts/browser-isolated-body-marker.mitcad-ui (also run by
# tools/ui-macos-browser-isolated-body-marker-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/browser-isolated-body-marker.json):
# Isolate from the view's menu marks the exact body rows isolated (one of
# two placements of a body, a top-level body, two bodies at once), not the
# occurrences that hold them; Isolate Component marks the occurrence
# instead; the marker stays while the eye hides the row and follows
# Unisolate, Undo and Redo; a body that is also not selectable has both
# markers, the filter nearest the eye, with clickable, aligned eyes, in
# Classic and on Right. Run in the Floating and in the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-isolated-body-marker-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-browser-isolated-body-marker.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/browser-isolated-body-marker.json" \
  --save "$work/browser-isolated-body-marker.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-isolated-body-marker.mitcad-ui
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/browser-isolated-body-marker.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "browser isolated body marker driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Browser isolated marker Root/Bolt:1/Bodies/Shank: shown' "$chrome: the body isolated from the view marked"
  ui_expect_log 'Browser unselectable marker Root/Bodies/Base: shown' "$chrome: Base isolated and not selectable"
  ui_expect_log 'TestDriver: done' "$chrome: the isolated body marker"
done
ui_finish 'UI Browser isolated body marker'
