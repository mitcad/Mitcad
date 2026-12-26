#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowComments.cpp app/view/Comments.cpp app/view/CommentsWindow.cpp
# check-all sources: app/view/CommentImages.cpp app/view/CommentMarkup.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document core/model/src/file core/model-leaves/src/file core/model-api/src tools/cli
# check-all sources: tools/ui-scripts/comments-edit.mitcad-ui tools/ui-scripts/comments-edit-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/comments-attachments.json
# Editing comments and replies after they were written (mitcad#3549,
# mitcad#3738) on macOS, the shared scripts of tools/ui-comments-edit-test.sh
# in the Qt frontend, on a block mitcad-cli makes
# (tools/ui-scripts/comments-attachments.json) with comments and replies by
# the user and by an agent, their images real PNG files: in the Docked
# layout, the window narrowed to 820 x 520, Edit… on a comment, on an
# agent's reply and on a reply, Cancel and an unchanged OK, an addressed
# comment edited, the viewer's Remove Image; saved, the file keeps the
# images with their ids, the authors and the status; opened again in the
# Floating layout, a reply edited with a file attached and removed again.
# Usage: tools/ui-macos-comments-edit-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
work=$UI_OUT/files
mkdir -p "$work"
design=$work/comments-edit.mitcad
png=$here/../app/branding/png
# The image file Attach Image… takes: a 256 x 256 PNG.
cp "$png/mitcad-256.png" "$work/photo.png"
# The block, then C1 on the whole design by the user with two images, its
# reply 1 by the user with two, its reply 2 by an agent without any, and
# C2 on Extrude1 by the agent with one image, addressed (as the Linux
# test's jq adds them; python3 here, which ui_init requires).
python3 -I - "$here/ui-scripts/comments-attachments.json" "$png" "$work/design.json" << 'PY' || {
import base64, json, os, sys
source, png, out = sys.argv[1:4]
def image(file, name):
    with open(os.path.join(png, file), "rb") as f:
        return {"data": base64.b64encode(f.read()).decode("ascii"), "name": name}
with open(source, encoding="utf-8") as f:
    commands = json.load(f)
commands += [
    {"cmd": "add_comment", "text": "Round these corners", "target": {"design": True}, "author": "user",
     "attachments": [image("mitcad-128.png", "first.png"), image("mitcad-64.png", "second.png")]},
    {"cmd": "reply_comment", "id": "C1", "text": "Like these", "author": "user",
     "attachments": [image("mitcad-48.png", "third.png"), image("mitcad-32.png", "fourth.png")]},
    {"cmd": "reply_comment", "id": "C1", "text": "Which radius?", "author": "claude-code"},
    {"cmd": "add_comment", "text": "Check the wall thickness", "target": {"feature": "F2"},
     "author": "claude-code", "attachments": [image("mitcad-96.png", "fifth.png")]},
    {"cmd": "address_comment", "id": "C2", "resolution": "The walls are 2 mm", "author": "claude-code"},
]
with open(out, "w", encoding="utf-8") as f:
    json.dump(commands, f)
PY
  echo 'FAIL: the design commands'
  exit 1
}
"$cli" run "$work/design.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  echo 'FAIL: the design was not made'
  exit 1
}
export MITCAD_TEST_WORK=$work

# run_phase script arguments...: one of the scripts on the design.
run_phase() {
  local script=$1
  shift
  MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui \
    ui_run_app "$script" --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design" "$@"
  ui_expect_log '^TestDriver: done' "$script: the shared steps"
  ui_expect_no_log 'TestDriver: FAIL' "$script: no failed step"
}

run_phase comments-edit --chrome=docked
ui_expect_log '^Comment C1 image A6: photo[.]png, image/png, 256 x 256$' 'C1: an image replaced by a file'
ui_expect_log '^Comment C1 reply 2 image A7: capture[.]png' "the agent's reply: an annotated capture added"
ui_expect_log '^Comment edit unchanged: C2$' 'an unchanged OK sends nothing'
ui_expect_log '^Comment image removed: C2 A5$' "the viewer's Remove Image"
[ "$UI_FAILURES" = 0 ] || exit 1
python3 -I - "$design" > "$work/saved.json" << 'PY' || ui_fail "cannot read $design"
import json, sys
with open(sys.argv[1], encoding="utf-8") as f:
    saved = json.load(f)
images = [[a["comment"], a.get("reply") or 0, a["id"], a["name"]] for a in saved["comment_attachments"]]
first, second = saved["comments"][0], saved["comments"][1]
print(json.dumps([images, first["text"], first["replies"][0]["text"], first["replies"][1]["text"],
                  first["replies"][1]["author"], second["status"], second["resolution"], second["author"]],
                 separators=(",", ":")))
PY
actual=$(cat "$work/saved.json")
expected='[[["C1",0,"A2","second.png"],["C1",0,"A6","photo.png"],["C1",1,"A3","third.png"],["C1",2,"A7","capture.png"]],'
expected+='"Round these corners 2 mm","Like these","Which radius, 2 or 3 mm?","claude-code",'
expected+='"addressed","The walls are 2 mm","claude-code"]'
if [ "$actual" = "$expected" ]; then
  ui_pass 'saved: the kept images with their ids, the new ones, the authors and the status'
else
  ui_fail "the saved comments are $actual"
fi
run_phase comments-edit-reopen --chrome=floating
ui_expect_log '^Comment C1 reply 1: user: Like this one$' 'the Floating layout: a reply edited'
if grep -q '^Recompute failed' "$UI_LOG_FILE"; then ui_fail 'a recompute failed'; fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt editing comments and replies (mitcad#3549)'
