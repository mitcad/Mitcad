#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/MoveDragMotion.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionProxy.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp tools/ui-move-rings-lib.sh
# Free Move's Y ring after a Z turn (mitcad#6118) on the design of MitCad
# Cloud report 2363, when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-2363/, the reporter's archive; never
# committed; the archive and its design found by their content ids, the
# test skipped without the folder and failed when the folder has neither).
# The component placed last, inside a sub-assembly, in Move/Copy with Free
# Move and Pivot Middle: Z Angle -90 deg, the Y ring past 140 deg and back,
# then all the way round. The X Angle alone changes; before, the three
# angles swapped to the other set that makes the same turn near 135 deg,
# and the Y Angle ended at 360 deg. The same on a small design, and the
# other commands: tools/ui-move-free-rings-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-free-rings-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-move-rings-lib.sh"
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-move-free-rings-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2363"
mkdir -p "$WORK/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 03c2e92f ]; then
    (cd "$WORK/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = a04a4b77 ] && { design=$candidate; break; }
done < <(find "$WORK/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 03c2e92f nor the design a04a4b77"
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2363)"
  echo "PASS: Free Move's Y ring after a Z turn on the reported design (skipped)"
  exit 0
fi
cp "$design" "$WORK/reported.mitcad"

# The Browser rows of the occurrence placed last and of the one it is in,
# read from the design.
cat > "$WORK/rows.py" << 'EOF'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as file:
    design = json.load(file)
names = {component["uid"]: component["name"] for component in design["components"]}


def row(occurrence):
    return f'{names[occurrence["component"]]}:{occurrence["number"]}'


last = design["occurrences"][-1]
parent = next(o for o in design["occurrences"] if o["component"] == last["parent"])
print(f"Root/{row(parent)}")
print(f"Root/{row(parent)}/{row(last)}")
EOF
rows=$(python3 -I "$WORK/rows.py" "$WORK/reported.mitcad") || ui_fail 'the rows of the reported design were not read'
parent=$(sed -n 1p <<< "$rows")
placed=$(sed -n 2p <<< "$rows")

ui_start_display
ui_start_app --open "$WORK/reported.mitcad"
ui_step "fit (F6)"                       ui_key F6
# The rows in sight however the Browser opens: folded by Collapse All, then
# the sub-assembly opened.
ui_expect_log "Browser opened " "the Browser laid out the design's rows"
ui_mark
ui_step "right-click the root's row"     ui_click_logged "Browser Root" 3
ui_step "choose Collapse All"            ui_menu_choose "Collapse All"
ui_expect_new "Browser collapsed all" "the Browser folded"
ui_mark
ui_step "open the sub-assembly"          ui_click_logged "Browser arrow $parent"
ui_expect_new "Browser arrow $parent/" "its rows in sight"
ui_wait_idle

echo "=== Move/Copy: the component placed last, the Y ring after a Z turn"
ui_mark
ui_step "right-click its row"            ui_click_logged "Browser $placed" 3
ui_step "choose Move/Copy"               ui_menu_choose "Move/Copy"
ui_expect_new "Move/Copy Objects: 1 component [component C10 in O6/O13]" "Move/Copy on the component placed last"
ui_expect_new "Panel Move/Copy choices: move_type=components, type=free, pivot_kind=middle" "Free Move about its middle"
ui_wait_idle
ui_expect_new "Preview Move/Copy: ok" "previewed" 30
y_ring_after_quarter_turn "Move/Copy"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 components (Free Move)" "OK moves the component" 30
ui_wait_idle
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
echo "PASS: Free Move's Y ring after a Z turn on the reported design"
