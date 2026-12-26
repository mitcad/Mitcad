#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/StartGroups.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp
# check-all sources: tools/ui-scripts/cloud-move-project.mitcad-ui tools/ui-scripts/panel-message-top.json
# Move Project to MitCad Cloud… (mitcad#2467, mitcad#2486) on macOS, in the
# Qt frontend, as tools/ui-cloud-move-project-test.sh on Linux, against the
# stand-in for the service that mitcad-cli serves (cloud test-server), by
# the shared steps tools/ui-scripts/cloud-move-project.mitcad-ui: a project
# with a design in a folder and its .gitattributes and .gitignore; the
# Start page's add card in its move form lists the design and says the
# other files stay; it is moved with tags; after the move the band says
# where it went; the stand-in received the design and none of the other
# files, and the project keeps the tags.
# Usage: tools/ui-macos-cloud-move-project-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cloud-move-project}"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-move-project.XXXXXX")
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR" "$work/Lamp/parts"

# The project Lamp: a design in a folder, .gitattributes and .gitignore.
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/Lamp/parts/shade.mitcad" > "$UI_OUT/setup.log" 2>&1 &&
  "$cli" project create "$work/Lamp" --author "Mac Tester <mac@example.invalid>" >> "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
[ -f "$work/Lamp/.gitignore" ] || printf 'build/\n' > "$work/Lamp/.gitignore"
# A release marked in it (mitcad#6480): its file stays here.
mkdir -p "$work/Lamp/.mitcad/releases"
printf '{}\n' > "$work/Lamp/.mitcad/releases/0123456789ab.json"

# The stand-in service.
rm -f "$work/address"
"$cli" cloud test-server --address-file "$work/address" > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
export MITCAD_CLOUD_SERVICE
MITCAD_CLOUD_SERVICE=$(cat "$work/address")

export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots
MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/cloud-move-project.mitcad-ui \
  ui_run_app cloud-move-project --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$work/Lamp/parts/shade.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'

# What the stand-in received of the project Lamp: the design only.
files=$(curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" |
  python3 -I -c 'import json,sys; print("\n".join(f["path"] for f in json.load(sys.stdin)["files"] if "/Lamp/" in f["path"]))')
if echo "$files" | grep -q '/Lamp/parts/shade\.mitcad$'; then
  ui_pass 'the stand-in received the design'
else
  echo "$files" >&2
  ui_fail 'the design did not reach the stand-in'
fi
if echo "$files" | grep -qE '/Lamp/(\.gitignore|\.gitattributes|\.mitcad/releases/.*)$'; then
  echo "$files" >&2
  ui_fail 'a file that is not a design was uploaded'
else
  ui_pass 'none of the other files was uploaded'
fi
# The tags typed on the card, kept on the project Lamp by its path.
tags=$(curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" | python3 -I -c 'import json,sys; t=json.load(sys.stdin).get("tags",{}); print("|".join(",".join(v) for k,v in t.items() if k.split("/")[-1]=="Lamp"))')
if [ "$tags" = "desk-lamp,lighting" ]; then
  ui_pass 'the project kept its tags'
else
  ui_fail "the project did not keep its tags ($tags)"
fi
if [ -f "$work/Lamp/.gitignore" ]; then
  ui_pass 'the local project kept its other files'
else
  ui_fail 'the local project lost its .gitignore'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Move Project to MitCad Cloud'
