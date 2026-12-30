#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render/RenderMode.cpp app/render/RenderImageDialog.cpp app/render/RenderImagePanel.cpp
# check-all sources: app/render/RenderClient.cpp app/view/ViewController.cpp tools/cli
# The live rendered view rests during an output render (mitcad#5741,
# GitHub mitcad/Mitcad#1804, docs/rendering.md "Final render") through the
# real UI, on a red 60 x 40 x 20 mm block in View > Rendered, both the live
# view and the output render on the CPU:
#   - The live view refines to its samples; Render Image's long render
#     (3840 x 2160, many samples) stops the live view's worker (its process
#     is gone) before the render's own worker starts, and the view keeps
#     the last frame.
#   - While the image renders, a view change (Orthographic) and a scene
#     change (the block hidden with V) reach no worker: none starts, and no
#     view or scene is sent.
#   - Cancel ends the rest: a live worker starts again and gets the latest
#     scene (no bodies) and the latest view (orthographic), each once, and
#     renders that view to its samples.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-rest-test.sh

UI_APP=${UI_APP:-$(cd "$(dirname "$0")/.." && pwd)/build/dev/app/mitcad}
BUILD_DIR=$(cd "$(dirname "$UI_APP")/.." 2> /dev/null && pwd)
source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$BUILD_DIR/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-render-rest.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Few live samples: the live view converges quickly.
export MITCAD_RENDER_SAMPLES=8
# Both workers on the CPU (the render device setting).
mkdir -p "$UI_CONFIG/Mitcad"
printf '[render]\ndevice=cpu\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

cat > "$WORK/block.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "paint_red"},
  {"cmd": "set_render_settings", "ground": {"shadows": false}}
]
EOF
"$CLI" run "$WORK/block.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# expect_new_within seconds text description: like ui_expect_new, longer.
expect_new_within() { ui_expect_new "$2" "$3" "$1"; }

# expect_new_matching seconds regex description: a line matching the
# extended regular expression after the mark.
expect_new_matching() {
  for _ in $(seq 1 $(($1 * 5))); do
    tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE -- "$2" && { echo "ok   $3"; return; }
    ui_crashed && ui_fail "$3: the app crashed"
    sleep 0.2
  done
  ui_fail "$3: no line matching '$2' in the log"
}

# count_since line regex: the lines matching the regex after line `line`.
count_since() { tail -n +$(($1 + 1)) "$UI_LOG" | grep -cE -- "$2"; }

# set_field field value: types a value into a field of Render Image.
set_field() {
  ui_focus_dialog '^Render Image$'
  ui_type_in "Render image field $1" "$2"
  ui_key Return
}

ui_start_display
ui_start_app --open "$WORK/block.mitcad" --no-native-dialogs
ui_expect_log "Opened $WORK/block.mitcad" "the block opened"
ui_step "hide the layout grid" ui_command "Layout Grid"

echo "--- The live view refines"
ui_mark
ui_step "View > Rendered" ui_command "Rendered"
ui_expect_new "Rendered view on" "the mode is on"
expect_new_within 60 "Render worker ready" "the live worker is ready"
expect_new_matching 120 "^Render view [0-9]+: $MITCAD_RENDER_SAMPLES samples in" "the live view has its samples"

echo "--- Render Image's long render: the live view rests"
ui_step "Render Image (search)" ui_command "Render Image"
ui_expect_log "Render image dialog opened" "the dialog opened"
ui_focus_dialog '^Render Image$'
ui_expect_log "Render image field output.width at" "the dialog logs its fields"
ui_mark
ui_step "Size: 3840 x 2160" ui_choose "Render image size" 6
ui_expect_new "Render setting output.size = 3840 x 2160" "a size preset"
ui_step "samples 65536" set_field output.samples 65536
ui_expect_new "Render setting output.samples = 65536" "many samples"
ui_mark
ui_step "Render" ui_click_logged "Render image render"
expect_new_within 20 "Rendered view rests during an output render: worker stopped (pid " \
  "the output render stopped the live worker"
live=$(grep -o "Rendered view rests during an output render: worker stopped (pid [0-9]*)" "$UI_LOG" | tail -1 |
  sed 's/.*(pid \([0-9]*\))/\1/')
[ -n "$live" ] || ui_fail "no pid of the live worker"
kill -0 "$live" 2> /dev/null && ui_fail "the live worker $live still runs"
echo "ok   the live worker $live is gone"
expect_new_within 30 "Render image started: 3840 x 2160, 65536 samples, png, current view, 1 bodies" \
  "the output render started"
rested=$(grep -n "Rendered view rests during an output render: worker stopped" "$UI_LOG" | tail -1 | cut -d: -f1)
started=$(grep -n "Render image started: 3840 x 2160" "$UI_LOG" | tail -1 | cut -d: -f1)
[ "$rested" -lt "$started" ] || ui_fail "the live worker stopped only after the output render started"
echo "ok   the live worker stopped before the output render started"
job=$(grep -o "Render image started: .* (pid [0-9]*)" "$UI_LOG" | tail -1 | sed 's/.*(pid \([0-9]*\))/\1/')
expect_new_within 30 "Render image progress " "the output render reports its progress"

echo "--- A view and a scene change while it renders reach no worker"
during=$(wc -l < "$UI_LOG")
ui_focus_main
ui_step "a view change (Orthographic)" ui_command "Orthographic"
ui_mark
ui_step "select Body1's row" ui_click_logged "Browser Root/Bodies/Body1"
ui_step "hide it (V)" ui_key v
ui_expect_new "Bodies shown: none" "a scene change: the block is hidden"
sleep 2
[ -n "$job" ] && kill -0 "$job" 2> /dev/null || ui_fail "the output render ended by itself"
[ "$(count_since "$during" "^Render worker ready")" -eq 0 ] || ui_fail "a live worker started during the output render"
[ "$(count_since "$during" "^Render view [0-9]+: (orthographic|perspective) ")" -eq 0 ] ||
  ui_fail "a view was sent during the output render"
[ "$(count_since "$during" "^Render scene [0-9]+: ")" -eq 0 ] || ui_fail "a scene was sent during the output render"
echo "ok   no worker started, no view and no scene sent while the image renders"

echo "--- Cancel: the live view goes on with the latest view and scene"
ui_focus_dialog '^Render Image$'
ui_mark
ui_step "Cancel" ui_click_logged "Render image cancel"
expect_new_within 10 "Render image cancelled" "the output render is cancelled"
expect_new_within 20 "Rendered view rests no longer: worker started" "the rest ended"
expect_new_within 60 "Render worker ready" "a live worker is ready again"
expect_new_matching 60 "^Render scene [0-9]+: 0 bodies" "the latest scene (no bodies) went to it"
expect_new_matching 60 "^Render view [0-9]+: orthographic " "the latest view (orthographic) went to it"
view=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -oE "^Render view [0-9]+: orthographic " | tail -1 | tr -dc 0-9)
expect_new_matching 120 "^Render view $view: $MITCAD_RENDER_SAMPLES samples in" "the live view renders on"
[ "$(count_since "$UI_MARK" "^Render scene [0-9]+: ")" -eq 1 ] || ui_fail "the scene was sent more than once"
[ "$(count_since "$UI_MARK" "^Render view [0-9]+: (orthographic|perspective) ")" -eq 1 ] ||
  ui_fail "the view was sent more than once"
echo "ok   the latest scene and view were sent once each"
ui_crashed && ui_fail "the app ended"

ui_finish "UI render rest"
