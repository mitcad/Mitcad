#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/MainWindowStart.cpp app/MainWindow.hpp app/framework/AppSettings.cpp
# check-all sources: core/vcs core/model/src/file/settings.rs tools/cli tools/ui-scripts/git-background-sync.mitcad-ui
# Git projects follow their remote by themselves (mitcad#2348) through the
# real UI, by the shared driver script
# tools/ui-scripts/git-background-sync.mitcad-ui (the Windows counterpart is
# tools/ui-windows-git-background-sync-test.ps1, the macOS one
# tools/ui-macos-git-background-sync-test.sh). A bare repository and clones
# of it: one outside the projects folder records a newer version of
# plate.mitcad after three more were made in the projects folder, each
# fetched since:
#   Yard   nothing local: the Start page's background sync takes the newer
#          version (a fast-forward), its mark gone;
#   Bench  plate.mitcad changed and not recorded: left as it is, its mark
#          kept with the reason;
#   Desk   opened with other.mitcad, checks only when asked: other.mitcad
#          changed and not saved, so Check for Newer Versions leaves the
#          newer version.
# Afterwards Yard has the newer version, Bench and Desk their old one and
# Bench its change.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-git-background-sync-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-git-background-sync.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
unset GIT_SSH GIT_ASKPASS GIT_SSH_COMMAND
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
server=$work/server/team.git
elsewhere=$work/elsewhere/team

cli() {
  "$CLI" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; }
}
box() {
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 20, "height": %s, "operation": "new_body"}}]\n' \
    "$1" > "$work/box-$1.json"
  echo "$work/box-$1.json"
}

echo "--- A bare repository; a clone outside the projects folder with plate.mitcad and other.mitcad"
mkdir -p "$MITCAD_PROJECTS_DIR" "$work/server" "$work/elsewhere"
git init -q --bare "$server" || ui_fail "git init --bare"
cli project create "$elsewhere" --author "$author" --url "$server"
# Without edit locks: the lock taken at Desk's opening would check the
# remote, and the background sync would take the newer version before
# other.mitcad is changed.
cli project settings "$elsewhere" --set '{"shared": {"edit_locks": {"enabled": false}}}' --author "$author"
cli run "$(box 5)" --save "$elsewhere/plate.mitcad"
cli run "$(box 5)" --save "$elsewhere/other.mitcad"
cli version save "$elsewhere/plate.mitcad" "$elsewhere/other.mitcad" -m "The plate and the other" --author "$author"
git -C "$elsewhere" push -q origin main || ui_fail "git push"

echo "--- Yard, Bench and Desk cloned into the projects folder"
for name in Yard Bench Desk; do
  cli clone "$server" "$MITCAD_PROJECTS_DIR/$name"
done
cli project settings "$MITCAD_PROJECTS_DIR/Yard" --set '{"local": {"name": "Yard"}}' --author "$author"
cli project settings "$MITCAD_PROJECTS_DIR/Bench" --set '{"local": {"name": "Bench"}}' --author "$author"
# Desk is checked only when asked: its change comes before the check.
cli project settings "$MITCAD_PROJECTS_DIR/Desk" --set '{"local": {"name": "Desk", "sync": {"check_minutes": 0}}}' \
  --author "$author"

echo "--- A newer version of plate.mitcad recorded and pushed from the other clone"
cli run "$(box 9)" --save "$elsewhere/plate.mitcad"
cli version save "$elsewhere/plate.mitcad" -m "A taller plate" --author "$author"
git -C "$elsewhere" push -q origin main || ui_fail "git push"
newer=$(git -C "$elsewhere" rev-parse HEAD)
for name in Yard Bench Desk; do
  git -C "$MITCAD_PROJECTS_DIR/$name" fetch -q origin || ui_fail "git fetch in $name"
done
older=$(git -C "$MITCAD_PROJECTS_DIR/Yard" rev-parse HEAD)
[ "$older" != "$newer" ] || ui_fail "the clones have the newer version already"
# Bench: plate.mitcad changed and not recorded.
cli run "$(box 7)" --save "$MITCAD_PROJECTS_DIR/Bench/plate.mitcad"
[ -n "$(git -C "$MITCAD_PROJECTS_DIR/Bench" status --porcelain -- plate.mitcad)" ] ||
  ui_fail "Bench's change is not seen by git"
echo "ok   three clones behind by one version"

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/git-background-sync.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$MITCAD_PROJECTS_DIR/Desk/other.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
ui_expect_log 'Background sync: Yard took 1 version' "Yard took the newer version in the background"
ui_expect_log 'Background sync: Bench left: local changes: ' "Bench was left as it is"
ui_expect_log 'Background sync: Desk left: other.mitcad has unsaved changes (open)' \
  "the open project with an unsaved design was left as it is"

# Yard: the newer version, its folder clean; Bench and Desk: their old one.
[ "$(git -C "$MITCAD_PROJECTS_DIR/Yard" rev-parse HEAD)" = "$newer" ] || ui_fail "Yard does not have the newer version"
[ -z "$(git -C "$MITCAD_PROJECTS_DIR/Yard" status --porcelain)" ] || ui_fail "Yard's folder has changes after the sync"
echo "ok   Yard has the newer version"
[ "$(git -C "$MITCAD_PROJECTS_DIR/Bench" rev-parse HEAD)" = "$older" ] || ui_fail "Bench was changed"
[ -n "$(git -C "$MITCAD_PROJECTS_DIR/Bench" status --porcelain -- plate.mitcad)" ] || ui_fail "Bench lost its change"
echo "ok   Bench is as it was, its change kept"
[ "$(git -C "$MITCAD_PROJECTS_DIR/Desk" rev-parse HEAD)" = "$older" ] || ui_fail "Desk was changed"
echo "ok   Desk is as it was"
# Nothing was sent: the server has the other clone's versions only.
[ "$(git --git-dir "$server" rev-parse main)" = "$newer" ] || ui_fail "the server's branch moved"
echo "ok   the server has the other clone's versions"

ui_finish "UI git background sync test"
