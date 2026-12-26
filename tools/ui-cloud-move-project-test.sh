#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/StartGroups.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp
# check-all sources: tools/ui-scripts/cloud-move-project.mitcad-ui tools/ui-scripts/panel-message-top.json
# Move Project to MitCad Cloud… (mitcad#2467, mitcad#2486) against the
# stand-in for the service that mitcad-cli serves (cloud test-server), on
# Xvfb, by the shared steps tools/ui-scripts/cloud-move-project.mitcad-ui
# (the Windows counterpart is tools/ui-windows-cloud-move-project-test.ps1,
# the macOS one tools/ui-macos-cloud-move-project-test.sh): a project with
# a design in a folder and its .gitattributes and .gitignore; the Start
# page's add card in its move form lists the design and says the other
# files and the release marked in the project stay; it is moved with tags;
# after the move the band says where it went; the stand-in received the design and none of the other files, and
# the project keeps the tags.
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574).
# Usage: tools/ui-cloud-move-project-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-move-project.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME" "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

echo "--- The project Lamp: a design in a folder, .gitattributes and .gitignore"
mkdir -p "$work/Lamp/parts"
"$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$work/Lamp/parts/shade.mitcad" > "$work/setup.log" 2>&1 &&
  "$CLI" project create "$work/Lamp" --author "Ada Tester <ada@example.invalid>" >> "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the project was not made"
}
[ -f "$work/Lamp/.gitignore" ] || printf 'build/\n' > "$work/Lamp/.gitignore"
# A release marked in it (mitcad#6480): its file stays here.
mkdir -p "$work/Lamp/.mitcad/releases"
printf '{}\n' > "$work/Lamp/.mitcad/releases/0123456789ab.json"
echo "ok   the project is made"

echo "--- The stand-in service"
rm -f "$work/address"
"$CLI" cloud test-server --address-file "$work/address" > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-move-project.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/Lamp/parts/shade.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

# What the stand-in received of the project Lamp: the design only.
files=$(curl -s -X POST "$SERVICE/fake/state" |
  python3 -I -c 'import json,sys; print("\n".join(f["path"] for f in json.load(sys.stdin)["files"] if "/Lamp/" in f["path"]))')
echo "$files" | grep -q '/Lamp/parts/shade\.mitcad$' || { echo "$files" >&2; ui_fail "the design did not reach the stand-in"; }
echo "$files" | grep -qE '/Lamp/(\.gitignore|\.gitattributes|\.mitcad/releases/.*)$' && { echo "$files" >&2; ui_fail "a file that is not a design was uploaded"; }
echo "ok   the stand-in received the design and none of the other files"
# The tags typed on the card, kept on the project Lamp by its path.
tags=$(curl -s -X POST "$SERVICE/fake/state" | python3 -I -c 'import json,sys; t=json.load(sys.stdin).get("tags",{}); print("|".join(",".join(v) for k,v in t.items() if k.split("/")[-1]=="Lamp"))')
[ "$tags" = "desk-lamp,lighting" ] || ui_fail "the project did not keep its tags ($tags)"
echo "ok   the project kept its tags"
[ -f "$work/Lamp/.gitignore" ] || ui_fail "the local project lost its .gitignore"
echo "ok   the local project kept its other files"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Move Project to MitCad Cloud test"
