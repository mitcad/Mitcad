#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FormCommands.cpp app/commands/FormCage.cpp app/commands/FormCage.hpp
# check-all sources: app/commands/MoveDragMotion.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/view/FormCageOverlay.cpp
# check-all sources: app/MainWindowForm.cpp core/subdiv core/model-api/src/form.rs
# check-all sources: tools/ui-scripts/form-transform.mitcad-ui
# Edit Form's Transform (mitcad#5529) through the real UI, the shared input
# script tools/ui-scripts/form-transform.mitcad-ui in an empty design: a Form
# from a box cage, Edit Form opening on Transform; a face of the top picked
# shows three arrows, three rings, three plane squares and the scale knobs at
# its middle; Z Angle 45 and Z Distance 5 typed and applied make one undo step
# (Transform in Form1) that turns the face about its middle and moves it up;
# Undo Last Edit takes it back whole; the X Scale knob, the Z arrow and the XY
# square dragged apply an edit each when they are let go (mitcad#8224).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-form-transform-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-form-transform.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/form-transform.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Form Transform driver timed out'; exit 1; }
wait "$UI_RUNNER" || ui_fail 'the Form Transform steps failed'
grep -E '^Form edit (Transform in|undone|Form1: (picked|body))|^Handle world Edit Form |^Manipulator Edit Form (sx|tz|tx[+]ty) dragged' "$UI_LOG" |
  sed 's/^/     /'
ui_expect_log 'Handle world Edit Form tx+ty: plane at' 'the XY plane square at the picks'"'"' middle'
ui_expect_log 'Form edit Transform in Form1: done: {"angles":' 'Transform applied as one form.transform'
ui_expect_log 'Form edit Form1: picked vertices about' 'the picked face turned and moved'
ui_expect_log 'Form edit undone: 0 edit(s) left' 'Undo Last Edit took the whole transform back'
ui_expect_log 'Manipulator Edit Form sx dragged to' 'the X Scale knob dragged'
ui_expect_log 'Manipulator Edit Form tx+ty dragged to' 'the XY plane square dragged'
ui_expect_log 'TestDriver: done' 'a Form'"'"'s face turned and moved by Transform in one undo step'
ui_finish 'UI Form Transform'
