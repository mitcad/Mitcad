#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FormCommands.cpp app/commands/FormCage.cpp app/commands/FormCage.hpp
# check-all sources: app/view/FormCageOverlay.cpp app/view/WindowBoxLook.hpp app/MainWindowForm.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/subdiv core/model-api/src/form.rs tools/ui-scripts/form-pick-slide.mitcad-ui
# Edit Form's boxes over the cage, loops and strips by double-clicks, Slide
# Edge and Tab for Display (mitcad#7440) through the real UI, the shared
# input script tools/ui-scripts/form-pick-slide.mitcad-ui on a cylinder's cage, in the
# Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-form-pick-slide-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-form-pick-slide.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/form-pick-slide.mitcad-ui
ui_start_display

# pick_slide NAME [app arguments]: the script's steps in one layout.
pick_slide() {
  local name=$1
  shift
  echo "=== Form picks and Slide Edge, $name"
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Form picks driver timed out"; exit 1; }
  wait "$UI_RUNNER" || ui_fail "$name: the Form picks steps failed"
  UI_RUNNER=""
  grep -E '^Form cage (box|double-click)|^Form edit (Slide Edge in|undone)|^Edit Form: Display = ' "$UI_LOG" |
    sed 's/^/     /'
  ui_expect_log 'Form cage double-click: edges 15,16 -> 8 picked' "$name: a double-click picks the ring"
  ui_expect_log 'TestDriver: done' "$name: boxes, loops, Slide Edge and Tab"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  pick_slide "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  pick_slide "Docked" --chrome=docked
fi
ui_finish 'UI Form picks and Slide Edge'
