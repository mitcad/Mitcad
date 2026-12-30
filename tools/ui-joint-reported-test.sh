#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/MainWindowJoints.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionHold.cpp app/framework/ManipulatorOverlay.cpp tools/ui-joint-lib.sh
# Animate Joint (mitcad#1701, mitcad#1790) on the reported design of GitHub
# #256 (MITCAD_MITCAD_REPORTED, github-256/; never committed; without it the
# test exits 77, which the check counts as skipped): a small mechanism whose
# Animate was slow. Its first revolute joint driven by a position is
# animated from the browser's joint menu: back and forth over three passes
# or more, every frame from the joint solver and none computed as a preview,
# until Esc. On a design of mitcad-cli: ui-joint-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh"
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
command -v python3 > /dev/null || { echo "skipped: no python3 here to read the reported design"; exit 77; }
reported_in_zip github-256 "$WORK"

# The first revolute joint (or as-built joint) driven by a position.
JOINT=$(python3 -I -c '
import json, sys
design = json.load(open(sys.argv[1], encoding="utf-8"))
for f in design.get("features", []):
    if f.get("type") in ("joint", "as_built_joint") and f.get("kind") == "revolute" and "rz" in (f.get("position") or {}):
        print(f["name"])
        break
' "$REPORTED")
[ -n "$JOINT" ] || ui_fail "the reported design has no driven revolute joint"

ui_start_display
UI_WINDOW_WAIT=180 ui_start_app --open "$REPORTED"
wait_opened "$REPORTED"
# A design longer than the browser opens folded below the root (mitcad#426).
ui_step "scroll the browser to the joint"  ui_browser_reveal "Browser Root/Joints/$JOINT"
if ! ui_place_valid "Browser Root/Joints/$JOINT"; then
  ui_browser_reveal "Browser arrow Root/Joints"
  ui_step "open the Joints folder"         ui_click_logged "Browser arrow Root/Joints"
  ui_step "scroll the browser to the joint"  ui_browser_reveal "Browser Root/Joints/$JOINT"
fi
ui_expect_log "Browser Root/Joints/$JOINT at" "the joint's row in the browser"
ui_mark
ui_step "joint's menu (right click)"       ui_click_logged "Browser Root/Joints/$JOINT" 3
ui_expect_new "Context menu: Edit $JOINT | Drive $JOINT | Animate $JOINT" "the joint's menu offers Animate"
ui_step "animate"                          ui_menu_choose "Animate $JOINT"
ui_expect_new "Animating $JOINT rz: back and forth from " "the animation starts"
ui_expect_new "in 1440 ms, from " "a pass of 36 frames in 1440 ms"
ui_expect_new "frames by the joint solver" "every frame from the joint solver"
animation_passes "$JOINT"
ui_mark
ui_step "stop (Esc)"                       ui_key Escape
animation_stopped "$JOINT" none

ui_finish "UI Animate Joint on the reported design"
