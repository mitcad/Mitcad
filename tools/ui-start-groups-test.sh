#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartGroups.cpp app/files/StartAddCard.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp app/projects/ProjectsTree.cpp
# The Start page's projects grouped by where they live (mitcad#2336) on Xvfb
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server --scenario groups), with fresh preferences (MitCad Cloud off),
# the keychain off and curl as the browser of the sign-in, and two projects
# in the projects folder: Shop (local) and Team (its versions also in a git
# remote, a bare repository standing in for it). The shared steps
# tools/ui-scripts/start-groups.mitcad-ui (also run on Windows and macOS):
# the Projects group alone while off, Team with the git-remote icon and no
# cloud wording; Turn on MitCad Cloud shows My public projects with its
# usage; a free account's menu without Make Private…; a folder made and
# renamed in place, a project dragged into it and moved back by Undo; the
# folder deleted and restored by Undo (mitcad#2386); New Public Project…
# from its add row; the Projects group folded and unfolded. The stand-in
# then holds the folder Garden shed and the project Bird feeder, Lamp
# shade back at the top, and nothing in its trash.
# Usage: tools/ui-start-groups-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-start-groups.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# The two projects (as tools/ui-start-page-test.sh makes them).
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$WORK/projects
mkdir -p "$MITCAD_PROJECTS_DIR" "$WORK/remotes"
project_cli() {
  "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log" >&2; ui_fail "mitcad-cli $*"; }
}
project_cli project init "$MITCAD_PROJECTS_DIR/Shop" --author "$author"
project_cli run "$here/ui-scripts/start-page.json" --save "$MITCAD_PROJECTS_DIR/Shop/plate.mitcad"
project_cli version save "$MITCAD_PROJECTS_DIR/Shop/plate.mitcad" -m "Add the plate" --author "$author"
git init -q --bare "$WORK/remotes/team.git" || ui_fail "git init --bare"
project_cli project create "$MITCAD_PROJECTS_DIR/Team" --author "$author" --url "$WORK/remotes/team.git"
project_cli run "$here/ui-scripts/start-page.json" --save "$MITCAD_PROJECTS_DIR/Team/bolt.mitcad"
project_cli version save "$MITCAD_PROJECTS_DIR/Team/bolt.mitcad" -m "Add the bolt" --author "$author"
project_cli project settings "$MITCAD_PROJECTS_DIR/Team" --set '{"local": {"name": "Team"}}' --author "$author"
echo "ok   the projects are made"

"$CLI" cloud test-server --address-file "$WORK/address" --scenario groups > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_LOG_URLS=1
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
# The preference decides (off with fresh preferences), not the test hook.
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/start-groups.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of start-groups.mitcad-ui timed out"
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of start-groups.mitcad-ui failed"; }
UI_RUNNER=""

ui_expect_log 'Start page project text Team: git-remote, Versions also in a git remote' 'the git project: its own icon and words'
ui_expect_log 'Start page group public: Archive/ | Workshop/ | Lamp shade | Terrace' 'My public projects once MitCad Cloud is on'
ui_expect_log 'Cloud spaces: folder made Garden in My public projects' 'a folder made'
ui_expect_log 'Cloud spaces: renamed Garden to Garden shed' 'renamed in place'
ui_expect_log 'Cloud spaces: moved Lamp shade to Garden shed' 'a project dragged into it'
ui_expect_log 'Cloud spaces: undone: Moved Lamp shade back.' 'moved back by Undo'
ui_expect_log 'Cloud spaces: deleted Garden shed' 'the folder deleted'
ui_expect_log 'Cloud spaces: undone: Restored Garden shed.' 'restored by Undo'
ui_expect_log 'Cloud spaces: made project Bird feeder in My public projects' 'New Public Project from its add row'
ui_expect_log 'TestDriver: done' 'the shared steps'
if grep -E '^Start page project text .*[Cc]loud' "$UI_LOG" > /dev/null; then
  ui_fail 'a project on this computer is called a cloud project'
fi
echo "ok   no git project called a cloud project"
if grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG"; then
  ui_fail 'a token is in the log'
fi
echo "ok   no token in the log"

curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/spaces" > "$WORK/fake.json" ||
  ui_fail "the stand-in's control spaces"
python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); r={x["path"]: x for x in d["resources"]}; sys.exit(0 if r.get("Ada Example/Garden shed", {}).get("kind") == "folder" and "Ada Example/Lamp shade" in r and "Ada Example/Bird feeder" in r and not r["Ada Example/Bird feeder"]["private"] and not d.get("trash") else 1)' \
  "$WORK/fake.json" || { cat "$WORK/fake.json"; echo; ui_fail "the stand-in's folders and projects"; }
echo "ok   the stand-in holds Garden shed, Lamp shade at the top and Bird feeder, its trash empty"
ui_finish 'UI Start page: projects grouped by where they live, a cloud folder made, renamed, a project moved and moved back, the folder deleted and restored, New Public Project'
