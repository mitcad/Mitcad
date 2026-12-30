#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowComments.cpp app/view/Comments.cpp app/view/CommentsWindow.cpp
# check-all sources: app/view/CommentImages.cpp app/view/CommentMarkup.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document core/model/src/file core/model-leaves/src/file core/model-api/src tools/cli
# check-all sources: tools/ui-scripts/comments-edit.mitcad-ui tools/ui-scripts/comments-edit-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/comments-attachments.json
# Editing comments and replies after they were written (mitcad#3549,
# GitHub mitcad/Mitcad#1186) through the real UI, the input scripts
# tools/ui-scripts/comments-edit.mitcad-ui and
# comments-edit-reopen.mitcad-ui, on a block mitcad-cli makes
# (tools/ui-scripts/comments-attachments.json) with comments and replies by
# the user and by an agent, their images real PNG files:
#   - In the Docked layout, the window narrowed to 820 x 520: Edit… on a
#     comment (one image removed, a file attached, the text changed: a
#     replacement keeping its sibling), on an agent's reply (an annotated
#     capture added, the text changed), on a reply (one image removed
#     alone); Cancel and an unchanged OK change nothing; an agent's
#     addressed comment edited stays addressed; the viewer's Remove Image
#     removes only that image.
#   - Saved: the file keeps the images with their ids, the authors and the
#     status.
#   - Opened again in the Floating layout: everything is there; Edit… on a
#     reply with a file attached and removed again before OK, the text
#     changed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-comments-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
command -v jq > /dev/null || { echo "jq is required"; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-comments-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/comments-edit.mitcad
export MITCAD_TEST_WORK=$work
png=$root/app/branding/png
# The image file Attach Image… takes: a 256 x 256 PNG.
cp "$png/mitcad-256.png" "$work/photo.png"
# The block, then C1 on the whole design by the user with two images, its
# reply 1 by the user with two, its reply 2 by an agent without any, and
# C2 on Extrude1 by the agent with one image, addressed.
image() { jq -n --arg data "$(base64 -w0 "$png/$1")" --arg name "$2" '{data: $data, name: $name}'; }
jq --argjson a1 "$(image mitcad-128.png first.png)" --argjson a2 "$(image mitcad-64.png second.png)" \
  --argjson a3 "$(image mitcad-48.png third.png)" --argjson a4 "$(image mitcad-32.png fourth.png)" \
  --argjson a5 "$(image mitcad-96.png fifth.png)" '. + [
    {"cmd": "add_comment", "text": "Round these corners", "target": {"design": true}, "author": "user",
     "attachments": [$a1, $a2]},
    {"cmd": "reply_comment", "id": "C1", "text": "Like these", "author": "user", "attachments": [$a3, $a4]},
    {"cmd": "reply_comment", "id": "C1", "text": "Which radius?", "author": "claude-code"},
    {"cmd": "add_comment", "text": "Check the wall thickness", "target": {"feature": "F2"},
     "author": "claude-code", "attachments": [$a5]},
    {"cmd": "address_comment", "id": "C2", "resolution": "The walls are 2 mm", "author": "claude-code"}
  ]' "$here/ui-scripts/comments-attachments.json" > "$work/design.json" || ui_fail 'the design commands'
"$cli" run "$work/design.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display

# run_phase <script> [app arguments...]: one of the scripts on the design.
run_phase() {
  local script=$1
  shift
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$design" "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$script: the shared steps"
}

run_phase comments-edit
ui_expect_log 'Comment C1 image A6: photo.png, image/png, 256 x 256' 'C1: an image replaced by a file'
ui_expect_log 'Comment C1 reply 2 image A7: capture.png' "the agent's reply: an annotated capture added"
ui_expect_log 'Comment edit unchanged: C2' 'an unchanged OK sends nothing'
ui_expect_log 'Comment image removed: C2 A5' "the viewer's Remove Image"
actual=$(jq -c '[[.comment_attachments[] | [.comment, (.reply // 0), .id, .name]],
  .comments[0].text, .comments[0].replies[0].text, .comments[0].replies[1].text, .comments[0].replies[1].author,
  .comments[1].status, .comments[1].resolution, .comments[1].author]' "$design") ||
  ui_fail "cannot read $design"
expected='[[["C1",0,"A2","second.png"],["C1",0,"A6","photo.png"],["C1",1,"A3","third.png"],["C1",2,"A7","capture.png"]],'
expected+='"Round these corners 2 mm","Like these","Which radius, 2 or 3 mm?","claude-code",'
expected+='"addressed","The walls are 2 mm","claude-code"]'
[ "$actual" = "$expected" ] || ui_fail "the saved comments are $actual"
echo "ok   saved: the kept images with their ids, the new ones, the authors and the status"
run_phase comments-edit-reopen --chrome=floating
ui_expect_log 'Comment C1 reply 1: user: Like this one' 'the Floating layout: a reply edited'
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish 'UI Comments edit'
