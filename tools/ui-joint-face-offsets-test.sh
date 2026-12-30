#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ManipulatorOverlay.cpp app/framework/Command.hpp
# check-all sources: core/model/src/joints.rs core/model/src/features/joint.rs core/model/src/document/joints.rs
# check-all sources: core/model-api/src/joints.rs tools/cli
# check-all sources: tools/ui-scripts/joint-face-offsets.mitcad-ui tools/ui-scripts/joint-face-offsets.json
# Joint's face points, offsets measured from faces and its icon rows
# (mitcad#5789), in the Floating and the Docked layout
# (tools/ui-scripts/joint-face-offsets.mitcad-ui on
# tools/ui-scripts/joint-face-offsets.json):
#   - Origin A and B over a planar face near a corner: the marker
#     captioned Corner at the corner, near an edge's middle Edge midpoint;
#     a click picks the corner with the face as its direction.
#   - X Offset's arrow dragged to where a face of each component lies
#     flush: the row takes the two faces as its reference at 0 mm. The X, Y
#     and Z arrows and the Angle ring in the axis colors.
#   - X Offset at 5 mm from the two faces (mitcad#5927): its arrow dragged
#     to where another pair of the faces lies 5 mm apart, the row takes that
#     pair at 5 mm; its × makes it a plain value again.
#   - Type and Slide Along as icon buttons in Joint and As-Built Joint;
#     Joint's Animate: Play only for Revolute and Slider, icon buttons for
#     Cylindrical, Pin-Slot, Planar and Ball; Play plays. Constraint Set's
#     Animate still a drop-down.
# tools/ui-joint-hover-origin-test.sh keeps Face center elsewhere on a face.
#
# Its time (mitcad#6803: 86 to 275 s on a loaded machine) went into the
# software renderer's frames of the whole scene, four samples each, and into
# the driver's ticks and pauses: hence the settings below.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-face-offsets-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-face-offsets.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/joint-face-offsets.json" --save "$work/joints.mitcad" || exit 1
# No multisampling (as mitcad#5989): the test reads logged places, colors by
# name, values and widgets, never the view's pixels. The samples are drawn by
# the UI tests that read pixels.
export MITCAD_VIEWPORT_AA=off
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms
# (as tools/ui-cube-navigate-test.sh): the script waits for what each step
# shows (a logged line, no job computing), not for a time.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
# Four moves a drag instead of eight, a frame or more each: every check of a
# drag is of where it ends.
export MITCAD_TEST_DRAG_STEPS=4
# Smooth view transitions off: Top and Fit move the camera at once, not in a
# glide of frames. Joint's Animate, which the script plays, has frames of its
# own and does not follow the setting.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  export MITCAD_TEST_INPUT=$here/ui-scripts/joint-face-offsets.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/joints.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "joint face offsets driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Joint X Offset snapped flush: face of Box:1 to face of Plate:1' \
    "$layout: the drag snapped flush and the row took the faces"
  ui_expect_log 'Joint X Offset snapped at 5 mm: face of Box:1 to face of Plate:1' \
    "$layout: the drag of a row at 5 mm snapped to another pair 5 mm apart (mitcad#5927)"
  ui_expect_log 'TestDriver: done' "$layout: face points, offsets from faces and the icon rows"
done
ui_finish 'UI joint face offsets'
