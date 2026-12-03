#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/MainWindowStart.cpp app/MainWindow.hpp app/framework/AppSettings.cpp
# check-all sources: core/vcs core/model/src/file/settings.rs tools/cli tools/ui-scripts/git-background-sync.mitcad-ui
# Git projects follow their remote by themselves (mitcad#2348) on macOS,
# through the test driver (tools/ui-scripts/git-background-sync.mitcad-ui,
# the same script as the Linux and Windows tests'): a bare repository and a
# clone of it outside the projects folder that records a newer version of
# plate.mitcad after three more clones were made in the projects folder,
# each fetched since. Yard (nothing local) takes it in the background, its
# mark gone; Bench (plate.mitcad changed, not recorded) is left with its
# mark and the reason; Desk, open with other.mitcad changed and not saved,
# does not take it.
# Usage: tools/ui-macos-git-background-sync-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-git-background-sync}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files/server" "$files/elsewhere"
# git's configuration of the test's own: the versions' author.
export GIT_CONFIG_GLOBAL=$files/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
unset GIT_SSH GIT_ASKPASS GIT_SSH_COMMAND
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Mac Tester <mac@example.invalid>"
export MITCAD_PROJECTS_DIR=$files/projects
projects=$MITCAD_PROJECTS_DIR
server=$files/server/team.git
elsewhere=$files/elsewhere/team
box() {
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 20, "height": %s, "operation": "new_body"}}]\n' \
    "$1" > "$files/box-$1.json"
}
setup() {
  local cli=$1
  mkdir -p "$projects" &&
    box 5 && box 7 && box 9 &&
    git init -q --bare "$server" &&
    "$cli" project create "$elsewhere" --author "$author" --url "$server" &&
    "$cli" project settings "$elsewhere" --set '{"shared": {"edit_locks": {"enabled": false}}}' --author "$author" &&
    "$cli" run "$files/box-5.json" --save "$elsewhere/plate.mitcad" &&
    "$cli" run "$files/box-5.json" --save "$elsewhere/other.mitcad" &&
    "$cli" version save "$elsewhere/plate.mitcad" "$elsewhere/other.mitcad" -m "The plate and the other" \
      --author "$author" &&
    git -C "$elsewhere" push -q origin main &&
    "$cli" clone "$server" "$projects/Yard" &&
    "$cli" clone "$server" "$projects/Bench" &&
    "$cli" clone "$server" "$projects/Desk" &&
    "$cli" project settings "$projects/Yard" --set '{"local": {"name": "Yard"}}' --author "$author" &&
    "$cli" project settings "$projects/Bench" --set '{"local": {"name": "Bench"}}' --author "$author" &&
    "$cli" project settings "$projects/Desk" --set '{"local": {"name": "Desk", "sync": {"check_minutes": 0}}}' \
      --author "$author" &&
    "$cli" run "$files/box-9.json" --save "$elsewhere/plate.mitcad" &&
    "$cli" version save "$elsewhere/plate.mitcad" -m "A taller plate" --author "$author" &&
    git -C "$elsewhere" push -q origin main &&
    git -C "$projects/Yard" fetch -q origin &&
    git -C "$projects/Bench" fetch -q origin &&
    git -C "$projects/Desk" fetch -q origin &&
    "$cli" run "$files/box-7.json" --save "$projects/Bench/plate.mitcad"
}
setup "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
newer=$(git -C "$elsewhere" rev-parse HEAD)
older=$(git -C "$projects/Yard" rev-parse HEAD)

MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=100 \
  MITCAD_TEST_INPUT=$here/ui-scripts/git-background-sync.mitcad-ui \
  ui_run_app git-background-sync --ui=qt --no-recovery --no-mcp --open "$projects/Desk/other.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
ui_expect_log '^Background sync: Yard took 1 version$' 'Yard took the newer version in the background'
ui_expect_log '^Background sync: Bench left: local changes: ' 'Bench was left as it is'
ui_expect_log '^Background sync: Desk left: other\.mitcad has unsaved changes \(open\)$' \
  'the open project with an unsaved design was left as it is'

if [ "$(git -C "$projects/Yard" rev-parse HEAD)" = "$newer" ] && [ -z "$(git -C "$projects/Yard" status --porcelain)" ]; then
  ui_pass 'Yard has the newer version'
else
  ui_fail 'Yard does not have the newer version, or its folder has changes'
fi
if [ "$(git -C "$projects/Bench" rev-parse HEAD)" = "$older" ] &&
  [ -n "$(git -C "$projects/Bench" status --porcelain -- plate.mitcad)" ]; then
  ui_pass 'Bench is as it was, its change kept'
else
  ui_fail 'Bench was changed'
fi
if [ "$(git -C "$projects/Desk" rev-parse HEAD)" = "$older" ]; then
  ui_pass 'Desk is as it was'
else
  ui_fail 'Desk was changed'
fi
if [ "$(git --git-dir "$server" rev-parse main)" = "$newer" ]; then
  ui_pass "the server has the other clone's versions"
else
  ui_fail "the server's branch moved"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt git-background-sync'
