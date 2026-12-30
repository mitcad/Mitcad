#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/TutorialGuide.cpp app/tutorials/TutorialGuide.hpp
# check-all sources: app/tutorials/MainWindowGuide.cpp app/MainWindow.hpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/guide-browser-eye.mitcad-ui tools/ui-scripts/guide-browser-eye.json
# A tutorial's selection step on a Browser row and the row's Show eye
# (mitcad#3802, GitHub mitcad/Mitcad#1315) through the real UI, the input
# script tools/ui-scripts/guide-browser-eye.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/guide-browser-eye.json), in the Floating
# and in the Docked layout: a press and a double-click on the target row's
# eye are held back with the Guide's note, with the Show eye Classic with no
# panel open, in a sketch and with a command's panel open, and with it Right
# with no panel open; the body stays shown, the selection and the step
# stay. Another row's eye
# stays free, another row's pick is a mismatch, the target row's name
# completes the step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-guide-browser-eye-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-guide-browser-eye.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/guide-browser-eye.mitcad-ui
"$cli" run "$here/ui-scripts/guide-browser-eye.json" --save "$work/guide-browser-eye.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the script on the design in that layout, with the
# settings the runs share (each run ends with the eye Classic again).
run_layout() {
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/guide-browser-eye.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "guide browser eye driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Guide: |Eye click|Visibility ' "$UI_LOG" | tail -30 >&2; ui_fail "guide browser eye driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Guide: step rowC Show eye of its target row held back (double-click)' "the target row's eye held back with no panel open, Classic ($1)"
  ui_expect_log 'Guide: step sketchC Show eye of its target row held back (press)' "the target row's eye held back in a sketch, Classic ($1)"
  ui_expect_log 'Guide: step commandC Show eye of its target row held back (press)' "the target row's eye held back with a command's panel open, Classic ($1)"
  ui_expect_log 'Visibility Root/Bodies/Body2: hidden' "another row's eye stays free ($1)"
  ui_expect_log 'Guide: step rowC done: body F1.b0 picked' "the target row's name completes the step, Classic ($1)"
  ui_expect_log 'Guide: step rowR Show eye of its target row held back (double-click)' "the target row's eye held back, Right ($1)"
  ui_expect_log 'Guide: step rowR done: body F1.b0 picked' "the target row's name completes the step, Right ($1)"
  ui_expect_log 'TestDriver: done' "the guide's Browser eye steps ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI guide step holds the target row Show eye'
