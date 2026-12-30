#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/DocumentSnapshot.hpp app/OcctViewer.cpp
# check-all sources: app/MainWindow.cpp app/icons/select-off.svg app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/document/selectable.rs core/model/src/document/plane_geometry.rs
# check-all sources: tools/ui-scripts/selectable.mitcad-ui tools/ui-scripts/selectable.json
# Selectable of a body's and a sketch's Browser row (mitcad#3244, GitHub
# mitcad/Mitcad#830) through the real UI, the input script
# tools/ui-scripts/selectable.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/selectable.json): a body left out of the view's picks
# stays shown and is skipped by clicks, a window and Shift, while the body
# under it is picked at the overlap; a sketch left out is skipped by Project
# and Intersect, which take the other sketch's line; both come back from
# their rows with the normal filters; one occurrence's body left out keeps
# the other occurrence's selectable; the row's marker left of the eye in
# Classic and on Right. Run in the Floating and in the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selectable-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selectable.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/selectable.json" --save "$work/selectable.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/selectable.mitcad-ui
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/selectable.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "selectable driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Unselectable in the view: F3.b0' "$chrome: Tower left out of the view's picks"
  ui_expect_log 'Browser unselectable marker Root/Sketches/Upper: shown' "$chrome: Upper's row marked"
  ui_expect_log 'Unselectable in the view: F1.b0 in O1' "$chrome: one occurrence's body left out"
  ui_expect_log 'TestDriver: done' "$chrome: skipped by clicks, windows, Shift, Project and Intersect, and back"
done
ui_finish 'UI selectable'
