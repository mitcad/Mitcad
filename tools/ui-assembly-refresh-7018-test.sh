#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/MainWindow.cpp
# check-all sources: app/MainWindowJoints.cpp app/MainWindowMotion.cpp app/OcctViewer.cpp app/view/PosedBodies.hpp
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp core/model/src/document/joints.rs tools/cli
# What the window does again after a change of an assembly (mitcad#7018),
# through the real UI, on a design mitcad-cli makes: Plate:1 (grounded) and
# Disc:1 on it with a revolute joint. The work is counted, not timed (the
# "Timing refresh" and "Refresh" lines of MITCAD_LOG_TIMING):
#   - Drive Joint previews two angles: no refresh and no undo step before
#     OK; OK makes one refresh and one undo step, which leaves the Timeline
#     and the Browser's rows as they are, and mitcad-cli reads the angle.
#   - A component's light bulb off and on: the rows it touches change, the
#     Timeline is not made again.
#   - Animate Joint solves its frames in a job (made 2 s longer): Esc is
#     taken meanwhile and nothing plays; animated again, each frame after the
#     first gives the view the disc alone, not both bodies.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its files stay in
# build/ui-assembly-refresh-7018, written over by the next run.
# Usage: tools/ui-assembly-refresh-7018-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$ROOT/build/ui-assembly-refresh-7018
mkdir -p "$WORK"
ui_clear_design_locks "$WORK"
FILE=$WORK/drive.mitcad
trap 'ui_cleanup' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Plate (O1): F1, F2 (its body); Disc (O2): F3, F4 (its body); Joint1: F5.
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Disc", "transform": {"translation": [20, 20, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 16},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Plate:1"},
  {"cmd": "add_joint", "kind": "revolute", "flip": true, "name": "Joint1",
    "a": {"occurrence": "Disc:1", "geometry": {"body": "F4.b0", "face": "F4:start(r{c1})"}},
    "b": {"occurrence": "Plate:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [20, 20, 10]}}},
  {"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Joint1", "solved": true}]}}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since pattern: the lines since the mark that match it; count: how many.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E -- "$1" || true; }
count() { since "$1" | grep -c . || true; }

# refreshed what: one refresh since the mark, and the Timeline kept in it.
refreshed() {
  local n
  ui_sync # past the refresh's last line
  n=$(count '^Timing refresh: ')
  [ "$n" -eq 1 ] || ui_fail "$1: $n refreshes, wanted one"
  [ "$(count '^Refresh: Browser [0-9]+ rows changed; Timeline kept$')" -eq 1 ] ||
    ui_fail "$1: $(since '^Refresh: ')"
  echo "ok   $1: one refresh, $(since '^Refresh: ' | sed 's/^Refresh: //')"
}

export MITCAD_LOG_TIMING=1
export MITCAD_TEST_JOB_SLEEP_MS="animate joint=2000"
ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_expect_log "Browser Root/Joints/Joint1" "the joint in the browser"
# A design longer than the browser opens folded below the root (mitcad#426).
if [[ $(grep -F "Browser Root/Joints/" "$UI_LOG" | grep -v "^Browser arrow\|^Browser eye" | tail -1) == *" out of sight" ]]; then
  ui_step "open Root/Joints"             ui_click_logged "Browser arrow Root/Joints"
fi

echo "--- Drive Joint: previews change nothing of the design, OK refreshes once"
ui_mark
ui_step "Joint1's menu (right click)"    ui_click_logged "Browser Root/Joints/Joint1" 3
ui_step "drive Joint1"                   ui_menu_choose "Drive Joint1"
ui_expect_new "Command Drive Joint started" "Drive Joint started"
ui_wait_idle
ui_mark
PREVIEWS=$UI_MARK
ui_step "30 degrees"                     ui_type_in "Panel Drive Joint input angle" "30"
ui_expect_new "Preview Drive Joint: ok" "30 degrees previewed"
ui_wait_idle
ui_mark
ui_step "75 degrees"                     ui_type_in "Panel Drive Joint input angle" "75"
ui_expect_new "Preview Drive Joint: ok" "75 degrees previewed"
ui_wait_idle
ui_sync
UI_MARK=$PREVIEWS
[ "$(count '^Timing refresh: ')" -eq 0 ] || ui_fail "the previews refreshed the window: $(since '^Timing refresh: ')"
echo "ok   two previews, no refresh"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Added Drive Joint" "the drive kept"
ui_expect_new "Refresh: " "the window refreshed"
ui_wait_idle
refreshed "OK"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
cat > "$WORK/check.json" << 'EOF'
[
  {"expect": {"query": {"query": "joints"}, "result": {"joints": [
    {"name": "Joint1", "solved": true, "values": {"rz": 1.3089969389957472}}]}}}
]
EOF
"$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
  { cat "$WORK/check.log"; ui_fail "the saved joint is not at 75 degrees"; }
echo "ok   the design holds the joint at 75 degrees"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Drive Joint1" "one undo step for the whole command"
ui_expect_new "Refresh: " "the window refreshed"
ui_wait_idle

echo "--- A light bulb: the rows it touches, not the Timeline"
ui_mark
ui_step "hide Disc:1"                    ui_click_logged "Browser eye Root/Disc:1"
ui_expect_new "Bodies shown: F2.b0 in O1" "the disc is hidden"
ui_expect_new "Refresh: " "the window refreshed"
ui_wait_idle
refreshed "the light bulb off"
ui_mark
ui_step "show Disc:1"                    ui_click_logged "Browser eye Root/Disc:1"
ui_expect_new "Bodies shown: F2.b0 in O1, F4.b0 in O2" "the disc is shown"
ui_expect_new "Refresh: " "the window refreshed"
ui_wait_idle
refreshed "the light bulb on"

echo "--- Animate Joint: its frames solved in a job, only the disc given to the view"
ui_mark
ui_step "animate (search)"               ui_command "Animate Joint"
ui_expect_new "Computing animate joint started" "the frames are solved in a job"
ui_key Escape # not a ui_step, which waits for the job first
ui_expect_new "Animation of Joint1 stopped: Esc (before its first frame)" "Esc is taken meanwhile"
ui_wait_idle
ui_sync
ui_expect_none "Animating Joint1" "nothing plays"
ui_mark
ui_step "animate again (search)"         ui_command "Animate Joint"
ui_expect_new "Animating Joint1 rz: " "the animation plays"
ui_expect_new "Animation of Joint1: pass 1 " "one pass"
ui_sync
frames=$(count '^Timing display: [0-9.]+ ms, 2 bodies, 0 new, [01] placed, 1 given$')
whole=$(count '^Timing display: [0-9.]+ ms, 2 bodies, 0 new(, 1 placed)?$')
[ "$frames" -ge 3 ] || ui_fail "only $frames frames gave the view the disc alone: $(since '^Timing display: ')"
[ "$whole" -le 1 ] || ui_fail "$whole frames gave the whole list, wanted the first alone: $(since '^Timing display: ')"
echo "ok   $frames frames with the disc alone, $whole with the whole list"
ui_key Escape
ui_expect_new "Animation of Joint1 stopped: Esc (" "Esc stops it"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI assembly refresh test"
