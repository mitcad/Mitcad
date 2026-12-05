#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartGroups.cpp app/files/StartAddCard.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp app/projects/ProjectsTree.cpp
# The Start page's projects grouped by where they live (mitcad#2336) on
# macOS: the shared steps tools/ui-scripts/start-groups.mitcad-ui against
# the stand-in for the service that mitcad-cli serves (cloud test-server
# --scenario groups), with fresh preferences (MitCad Cloud off), curl as the
# browser of the sign-in and two projects in the run's projects folder, Shop
# (local) and Team (its versions also in a git remote, a bare repository
# standing in for it): the Projects group alone while off, Team's git-remote
# icon; My public projects once on; a free account's menu; a folder made and
# renamed in place, a project dragged into it and moved back by Undo; the
# folder deleted and restored by Undo (mitcad#2386); New Public Project…
# from its add row; the Projects group folded and unfolded.
# The Linux test (tools/ui-start-groups-test.sh) also checks the stand-in's
# folders and projects afterwards.
#
# Usage: tools/ui-macos-start-groups-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-start-groups-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
command -v git > /dev/null || { echo "FAIL: git is required" >&2; exit 2; }
UI_TIMEOUT=240
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work" "$UI_ROOT/remotes"
setup() {
  "$cli" "$@" >> "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; echo "FAIL: mitcad-cli $*"; exit 1; }
}
# The two projects in the run's projects folder (ui_init's MITCAD_PROJECTS_DIR).
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
setup project init "$MITCAD_PROJECTS_DIR/Shop" --author "$author"
setup run "$here/ui-scripts/start-page.json" --save "$MITCAD_PROJECTS_DIR/Shop/plate.mitcad"
setup version save "$MITCAD_PROJECTS_DIR/Shop/plate.mitcad" -m "Add the plate" --author "$author"
git init -q --bare "$UI_ROOT/remotes/team.git" || { echo "FAIL: git init --bare"; exit 1; }
setup project create "$MITCAD_PROJECTS_DIR/Team" --author "$author" --url "$UI_ROOT/remotes/team.git"
setup run "$here/ui-scripts/start-page.json" --save "$MITCAD_PROJECTS_DIR/Team/bolt.mitcad"
setup version save "$MITCAD_PROJECTS_DIR/Team/bolt.mitcad" -m "Add the bolt" --author "$author"
setup project settings "$MITCAD_PROJECTS_DIR/Team" --set '{"local": {"name": "Team"}}' --author "$author"
"$cli" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
server=$!
trap 'kill "$server" 2> /dev/null' EXIT
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
MITCAD_CLOUD_SERVICE=$(cat "$work/address") MITCAD_TEST_KEYCHAIN=off MITCAD_START_PAGE=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_TEST_LOG_URLS=1 \
  MITCAD_TEST_INPUT=$here/ui-scripts/start-groups.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app start-groups --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Start page project text Team: git-remote, Versions also in a git remote$' 'the git project: its own icon and words'
ui_expect_log '^Start page group public: Archive/ \| Workshop/ \| Lamp shade \| Terrace$' 'My public projects once MitCad Cloud is on'
ui_expect_log '^Cloud spaces: folder made Garden in My public projects$' 'a folder made'
ui_expect_log '^Cloud spaces: renamed Garden to Garden shed$' 'renamed in place'
ui_expect_log '^Cloud spaces: moved Lamp shade to Garden shed$' 'a project dragged into it'
ui_expect_log '^Cloud spaces: undone: Moved Lamp shade back\.$' 'moved back by Undo'
ui_expect_log '^Cloud spaces: deleted Garden shed$' 'the folder deleted'
ui_expect_log '^Cloud spaces: undone: Restored Garden shed\.$' 'restored by Undo'
ui_expect_log '^Cloud spaces: made project Bird feeder in My public projects$' 'New Public Project from its add row'
ui_expect_log '^TestDriver: done' 'the shared groups steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed groups step'
# A regular expression, as the Linux test greps it: ui_expect_no_log takes
# its text literally, and the driver's trace of the script's own
# expect-never step holds that text.
if grep -Eq '^Start page project text .*[Cc]loud' "$UI_LOG_FILE"; then
  ui_fail 'no git project called a cloud project: a project on this computer is called a cloud project'
else
  ui_pass 'no git project called a cloud project'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Start page project groups'
