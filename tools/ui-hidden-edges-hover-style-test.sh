#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp
# check-all sources: app/view/HiddenEdgeLines.cpp app/view/HiddenEdgeLines.hpp app/view/DepthWrite.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp
# check-all sources: app/MainWindowBrowserHover.cpp app/resources/layout/default.json tools/cli app/framework/Theme.cpp
# check-all sources: tools/ui-scripts/hidden-edges-hover-style.mitcad-ui tools/ui-scripts/hidden-edges-hover-style.json
# View › Visual Style › Shaded with Hidden Edges on Hover (mitcad#5160,
# GitHub mitcad/Mitcad#1693) through the real UI, on a design that
# mitcad-cli makes (tools/ui-scripts/hidden-edges-hover-style.json: two
# boxes apart), in the Floating and then the Docked layout
# (tools/ui-scripts/hidden-edges-hover-style.mitcad-ui): chosen from the
# View menu and saved; the body under the pointer revealed (mitcad#5425:
# in its own colour under a faint veil of it, its edges behind its faces in
# HoverHiddenEdge, those in sight in the Body edge color, both read from
# the view's pixels, mitcad#6972), another body instead when the pointer
# moves to it, none off the bodies or with the pointer out of the
# view; a Browser row's hover still highlights its body, and the view's
# body is revealed again when the pointer comes back on it; a pick works
# in it; another style ends the reveal. Pictures of each layout for the
# look (docs/ui-conventions.md): build/ui-hidden-edges-hover-style/<layout>/
# 1-shaded.png (the style, nothing hovered), 2-revealed.png (Body1's top
# face hovered, Body1 revealed; the default Hover color, the light
# background), 3-left.png (the pointer out of the view), 4-light-hover.png
# (Body1 revealed with a light Hover color, #ffc8ff), 5-dark-light-hover.png
# (the same on the dark background) and 6-dark.png (the default Hover color
# on the dark background); the colors and the style are put back.
# The navigation bar's list is checked by tools/ui-view-nav-bar-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hidden-edges-hover-style-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the pictures in build/ui-hidden-edges-hover-style/
# (overwritten by the next run).
work=$root/build/ui-hidden-edges-hover-style
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
"$cli" run "$here/ui-scripts/hidden-edges-hover-style.json" --save "$work/boxes.mitcad" || exit 1
ui_start_display

# run <layout>: the script in the layout, to its end; its pictures in
# $work/<layout>.
run() {
  mkdir -p "$work/$1"
  export MITCAD_TEST_WORK=$work/$1
  export MITCAD_TEST_INPUT=$here/ui-scripts/hidden-edges-hover-style.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/boxes.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "hidden edges on hover driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
}

for layout in floating docked; do
  echo "=== $layout"
  run "$layout"
  ui_expect_log 'Visual style Shaded with Hidden Edges on Hover' "$layout: the style from the View menu"
  ui_expect_log 'View hover reveal: F1.b0 shown' "$layout: Body1 under the pointer revealed"
  ui_expect_log 'View hover reveal look: faces #' "$layout: Body1 in its own colour"
  ui_expect_log 'edges behind faces #4436a0, edges in sight #' "$layout: its edges behind its faces apart from those in sight"
  ui_expect_log ' pixels in #4436a0, 0 in #61656c, over' "$layout: an edge behind the body's face drawn in its own color"
  ui_expect_log ' pixels in #61656c, 0 in #4436a0, over' "$layout: an edge in sight drawn in the Body edge color"
  ui_expect_log 'Preferences: hover color #ffc8ff' "$layout: a light Hover color chosen"
  ui_expect_log 'Preferences: hover color #e040e0' "$layout: the default Hover color back"
  ui_expect_log 'View hover reveal: F2.b0 shown' "$layout: Body2 under the pointer revealed instead"
  ui_expect_log 'View hover reveal: hidden' "$layout: the reveal ends off the bodies and with another style"
  ui_expect_log 'Browser hover highlight: Root/Bodies/Body2 (1 bodies), ' "$layout: the Browser row's hover as before"
  ui_expect_log 'Browser hover highlight: none (0 bodies), ' "$layout: the row's hover ends back in the view"
  ui_expect_log 'Visual style Shaded with Visible Edges Only' "$layout: the previous style back"
  ui_expect_log 'TestDriver: done' "$layout: every step of the script"
  for picture in 1-shaded 2-revealed 3-left 4-light-hover 5-dark-light-hover 6-dark; do
    if [ -s "$work/$layout/$picture.png" ]; then
      echo "ok   $layout: picture $work/$layout/$picture.png"
    else
      ui_fail "$layout: no picture $work/$layout/$picture.png"
    fi
  done
done
ui_finish 'UI hidden edges on hover style'
