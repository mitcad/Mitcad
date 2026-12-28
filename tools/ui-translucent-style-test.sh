#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp
# check-all sources: app/PickContext.cpp app/PickContext.hpp
# check-all sources: app/MainWindowNavigationBar.cpp app/resources/layout/default.json tools/cli
# check-all sources: tools/ui-scripts/translucent-style.mitcad-ui tools/ui-scripts/translucent-style.json
# View › Visual Style › Translucent (mitcad#3256, GitHub mitcad/Mitcad#961)
# through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/translucent-style.json: two root bodies sharing a block,
# a hidden body, a Transparent one, a component with a body and a nested
# one with another), in the Floating and then the Docked layout
# (tools/ui-scripts/translucent-style.mitcad-ui): chosen from the View menu,
# the five shown bodies faint as the bodies outside the active component,
# the hidden one not drawn; a pick, the edges and vertices behind the faces
# (mitcad#7397) and Interference Analysis work in it;
# component activation keeps its ghosts; the previous style back restores
# the Transparent body's own level. The navigation bar's list is checked by
# tools/ui-view-nav-bar-test.sh, macOS by
# tools/ui-macos-translucent-style-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-translucent-style-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design in build/ui-translucent-style${UI_PASS_SUFFIX-}/ (overwritten
# by the next run).
work=$root/build/ui-translucent-style${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
"$cli" run "$here/ui-scripts/translucent-style.json" --save "$work/translucent.mitcad" || exit 1
ui_start_display

# run <layout>: the script in the layout, to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/translucent-style.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/translucent.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "translucent style driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  run "$layout"
  ui_expect_log 'Visual style Translucent' "$layout: Translucent from the View menu"
  ui_expect_log 'View translucent: 5 bodies at 80%' "$layout: the five shown bodies drawn translucent, the hidden one not"
  ui_expect_log 'View transparent faces: 1 body at 80%' "$layout: the Transparent body at least as faint as the others"
  ui_expect_log 'View translucent: 2 bodies at 80%' "$layout: the active component's bodies by the style, the others as its ghosts"
  ui_expect_log 'View translucent: none' "$layout: the previous style back"
  ui_expect_log 'TestDriver: done' "$layout: every step of the script"
done
ui_finish 'UI translucent style'
