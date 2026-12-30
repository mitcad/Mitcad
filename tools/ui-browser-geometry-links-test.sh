#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/browser/DocumentSnapshot.hpp app/browser/BrowserController.cpp app/icons/component-link.svg
# check-all sources: app/framework/TestDriver.cpp tools/cli core/model-commands/src/geometry_links.rs core/model/src/policy.rs
# check-all sources: tools/ui-scripts/browser-geometry-links.mitcad-ui tools/ui-scripts/browser-geometry-links.json
# Geometry links between components in the Browser (mitcad#3288, GitHub
# mitcad/Mitcad#969) through the real UI, the input script
# tools/ui-scripts/browser-geometry-links.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/browser-geometry-links.json): a sketch
# of Plate on the top face of Bracket's block at Bracket:2 and another with
# that face projected, linked, from Bracket:1; the block's Extrude1 row in
# each Bracket occurrence names the sketch that uses it there, each sketch's
# row names Extrude1 and its occurrence; a rename, a redefined plane (two
# links on one row), an undo and a deleted sketch follow at both ends; the
# other sketch arrangement (used sketches under their features) marks
# Extrude1's row in the Features folder. Run in the Floating and in the
# Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-geometry-links-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-browser-geometry-links.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/browser-geometry-links.json" --save "$work/links.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-geometry-links.mitcad-ui
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/links.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "geometry links driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Browser geometry links: Root/Bracket:1/Sketches/Sketch1/Extrude1: Used by Trace in Plate:1' \
    "$chrome: Extrude1 at Bracket:1 names Trace"
  ui_expect_log 'Root/Plate:1/Sketches/Mount: Uses Extrude1 in Bracket:2' "$chrome: Mount names Extrude1 at Bracket:2"
  ui_expect_log 'Used by Guide in Plate:1; Used by Mount in Plate:1' "$chrome: two links on one row, both listed"
  ui_expect_log 'Browser geometry links: Root/Bracket:2/Features/Extrude1: Used by Mount in Plate:1' \
    "$chrome: the used-sketches arrangement marks the Features folder's row"
  ui_expect_log 'TestDriver: done' "$chrome: renamed, redefined, undone and deleted, both ends follow"
done
ui_finish 'UI browser geometry links'
