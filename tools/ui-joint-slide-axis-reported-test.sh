#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp core/model/src/joints.rs tools/ui-joint-lib.sh
# A slider's axis in the preview (mitcad#4418) on the reporter's design
# (MitCad Cloud report 1674: MITCAD_MITCAD_REPORTED, cloud-1674/; never
# committed; the design, or the archive that holds it, found by its content
# id; without the folder the test exits 77, which the check counts as
# skipped, and it fails when the folder has neither): its slider joint
# edited from the timeline shows Slide Y along the tube (the design's Z),
# and Slide Z across it along the design's X; cancelled. On designs of
# mitcad-cli: ui-joint-slide-axis-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-slide-axis-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh"
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-slide-axis-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
reported_by_id cloud-1674 dc7df6bf 6ee3f3a1 "$WORK"
cp "$REPORTED" "$WORK/reported.mitcad"

# expect_way AXIS X,Y,Z WHERE: the edited joint's slide arrow, captioned
# Slide <AXIS>, points along the direction or against it; its log is read
# again after each sync until it does.
expect_way() {
  local way=""
  for _ in $(seq 1 30); do
    ui_sync
    way=$(last_arrow Joint)
    # 0.000,0.000,1.000 or 0.000,0.000,-1.000: the 1 with either sign.
    [ "${way/-1.000/1.000}" = "Slide $1: $2" ] && break
  done
  [ "${way/-1.000/1.000}" = "Slide $1: $2" ] ||
    ui_fail "the reporter's Slide $1 arrow is '$way', not $3"
  echo "ok   Slide $1 $3 ($way)"
}

ui_start_display
UI_WINDOW_WAIT=180 ui_start_app --chrome=floating --open "$WORK/reported.mitcad"
wait_opened "$WORK/reported.mitcad"
ui_place_valid "Timeline Joint12" || ui_fail "the slider joint is not in sight in the timeline"
ui_mark
ui_step "double-click the slider joint"    ui_double_click_logged "Timeline Joint12"
ui_expect_new "Editing F33 with Joint" "editing the reporter's slider joint" 60
ui_expect_new "Preview Joint: ok" "previewed" 60
# Origin B on the tube's side face, whose normal is along the design's X:
# the joint's Y along the tube, its Z across it.
expect_way Y "0.000,0.000,1.000" "along the tube (the design's Z)"
ui_step "slide along Z"                    ui_click_logged "Panel Joint input slide_axis=z"
expect_way Z "1.000,0.000,0.000" "across the tube (the design's X)"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Joint cancelled" "the edit cancelled"
ui_finish "UI Joint slide axis arrow on the reported design"
