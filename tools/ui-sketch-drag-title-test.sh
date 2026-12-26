#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/DocumentFrame.cpp app/DocumentFrame.hpp app/MainWindow.hpp core/model/src/document/appearances.rs
# check-all sources: app/view/ViewPaintLayer.cpp app/view/ViewPaintLayer.hpp app/view/PictureRows.hpp
# A sketch curve's drag neither sets the window title again at each step nor
# uploads the sketch overlay's whole picture at each step (mitcad#4322,
# GitHub mitcad/Mitcad#1440: on a native Wayland session each step's
# refresh set the title and the modified mark again, up to 50 ms a step,
# and each frame uploaded the whole view-sized overlay, so a drag ran at
# about 10 steps a second). With MITCAD_LOG_TIMING, in a sketch with a
# rectangle:
#   - the title and the modified mark still follow the design: the first
#     change of the new design logs "Timing title: …, … modified mark";
#   - the rectangle's top line dragged: every "Timing title" line of the drag
#     says "unchanged", and the overlay's paints compare with the one before
#     ("…, sketch overlay, rows … to … of …" or "…, unchanged"), at most one
#     whole picture going up;
#   - the refresh reads no appearance, as no body uses one ("Timing bodies
#     instances: …, 0 bodies, 0 appearances read", mitcad#4367: the whole
#     appearance library was read at every step); the held steps read no
#     bodies at all (mitcad#4899), only the drop's refresh does.
# The drag's timings themselves: tools/sketch-drag-timing.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-drag-title-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_LOG_TIMING=1

# since_mark pattern: how many lines logged since ui_mark match the extended
# regular expression.
since_mark() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE -- "$1"
}

ui_start_display
ui_start_app

echo "--- The title follows the design"
ui_step "create sketch on XY"            ui_create_sketch xy
ui_step "rectangle tool (R)"             ui_key r
ui_step "first corner at the origin"     ui_sketch_click 0 0
ui_step "opposite corner"                ui_sketch_click 40 20
ui_expect_log "Added rectangle 40 x 20 mm at (0, 0)" "a 40 x 20 rectangle"
ui_step "end the tool (Esc)"             ui_key Escape
ui_sync
MARKED=$(grep -cE '^Timing title: [0-9.]+ ms, (.*, )?modified mark' "$UI_LOG")
[ "$MARKED" -ge 1 ] || ui_fail "the modified mark was not set when the new design changed"
echo "ok   the modified mark set when the design changed"

echo "--- A drag of the rectangle's top line"
ui_mark
ui_step "drag the top line up"           ui_sketch_drag 20 20 20 30
ui_expect_new "Dragged c" "the line dragged"
ui_sync
TITLES=$(since_mark '^Timing title: ')
[ "$TITLES" -ge 2 ] || ui_fail "the drag logged only $TITLES title update(s); its steps refresh the window"
SET=$(since_mark '^Timing title: [0-9.]+ ms, (file path|title|modified mark)')
[ "$SET" -eq 0 ] || ui_fail "the drag set the window title or its mark $SET time(s) though neither changed"
echo "ok   $TITLES title updates during the drag, none reached the window"
COMPARED=$(since_mark '^Timing view paint layer: [0-9.]+ ms, sketch overlay, (rows [0-9]+ to [0-9]+ of [0-9]+|unchanged)$')
[ "$COMPARED" -ge 1 ] || ui_fail "no overlay paint of the drag was compared with the one before it"
WHOLE=$(since_mark '^Timing view paint layer: [0-9.]+ ms, sketch overlay$')
[ "$WHOLE" -le 1 ] || ui_fail "the drag sent the overlay's whole picture $WHOLE times"
echo "ok   $COMPARED overlay paint(s) compared with the one before, $WHOLE whole picture(s)"
# mitcad#4899: a held step reads no bodies; the drop's refresh does.
DROP=$(grep -n '^Dragged c' "$UI_LOG" | tail -1 | cut -d: -f1)
STEPREADS=$(sed -n "$((UI_MARK + 1)),$((DROP - 1))p" "$UI_LOG" | grep -c '^Timing bodies instances: ')
[ "$STEPREADS" -eq 0 ] || ui_fail "the held drag read the bodies $STEPREADS time(s)"
# mitcad#4367: that refresh reads only the appearances the bodies use, none
# in a design without bodies (the whole library was about a millisecond).
READS=$(since_mark '^Timing bodies instances: ')
[ "$READS" -ge 1 ] || ui_fail "the drop's refresh did not read the bodies"
NONE=$(since_mark '^Timing bodies instances: [0-9.]+ ms, 0 bodies, 0 appearances read$')
[ "$NONE" -eq "$READS" ] ||
  ui_fail "$((READS - NONE)) of the drag's $READS readings of the bodies read appearances though no body uses one"
echo "ok   no reading of the bodies in the held steps, $READS after the drop, no appearance read"

ui_finish 'UI sketch drag without title updates or whole overlay uploads'
