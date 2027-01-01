#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/MainWindow.hpp app/MainWindowMovement.cpp app/WindowManager.cpp app/browser/BrowserController.cpp app/commands/PrimitiveCommands.cpp app/projects/ProjectPicker.cpp
# check-all sources: core/vcs core/model/src/project_policy.rs core/model/src/document/in_place_chain.rs core/model/src/document/edit_in_place.rs core/model/src/document/save_component.rs core/ffi/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-next-project.mitcad-ui tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/nested-link-edit-sub.json tools/ui-scripts/nested-link-edit-top.json
# The component made while a linked design is edited in place, in a project
# with edit locks whose enforced design policy allows Hybrid only
# (mitcad#8060, GitHub mitcad/Mitcad#2122; the same outside projects:
# tools/ui-edit-in-place-next-test.sh). One MitCad on a clone of a bare
# repository in a folder (no network), driven by
# tools/ui-scripts/edit-in-place-next-project.mitcad-ui:
#   1. sub edited in place; New Component Z in its own file, a Hybrid design
#      by the policy; the question canceled: sub is edited on, its edit lock
#      held by the mode.
#   2. Open Linked Design of Z meanwhile: its tab takes Z's edit lock and can
#      be edited; closing it releases the lock and sends the versions.
#   3. Edit in Place of Z, the question's OK: sub saved and finished, its
#      lock released, Z's taken, Z edited in place.
#   4. Z's lock held by Sam (mitcad-cli in a clone of his own): the tab is
#      read-only and its banner says who edits Z, with Request Edit Access.
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-edit-in-place-next-project-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-edit-in-place-next-project.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
unset MITCAD_LOCK_TIME_SCALE
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_TEST_WORK=$work

# run_cli what arguments: mitcad-cli, its output shown when it fails.
run_cli() {
  local what=$1
  shift
  "$cli" "$@" > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli: $what"; }
}

# wait_for pattern seconds: a line of MitCad's log (grep -E), else a failure.
wait_for() {
  local _
  for _ in $(seq 1 $(($2 * 10))); do
    grep -aqE "$1" "$UI_LOG" && { echo "ok   $1"; return 0; }
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  grep -a 'TestDriver: FAIL' "$UI_LOG" >&2
  ui_fail "'$1' is not in the log"
}

team=$work/team.git
seed=$work/seed
git init -q --bare "$team"
run_cli "the project" project init "$seed" --author "Ada Tester <ada@example.invalid>"
mkdir "$seed/parts"
run_cli "part.mitcad" run "$here/ui-scripts/edit-in-place-part.json" --save "$seed/parts/part.mitcad"
(cd "$seed/parts" && run_cli "sub.mitcad" run "$here/ui-scripts/nested-link-edit-sub.json" --save "$seed/parts/sub.mitcad") || exit 1
# The top beside the folder of the design it links.
sed 's#"path": "sub.mitcad"#"path": "parts/sub.mitcad"#' "$here/ui-scripts/nested-link-edit-top.json" > "$work/top.json"
(cd "$seed" && run_cli "top.mitcad" run "$work/top.json" --save "$seed/top.mitcad") || exit 1
run_cli "the project's settings" project settings "$seed" --author "Ada Tester <ada@example.invalid>" --set \
  '{"shared": {"edit_locks": {"enabled": true, "idle_minutes": 10, "poll_seconds": 10}, "design_policy": {"default": "hybrid", "enforced": true, "allowed": ["hybrid"]}}}'
git -C "$seed" add -A
git -C "$seed" commit -qm "Add the assembly and its parts" || ui_fail "git commit"
git -C "$seed" push -q "$team" HEAD:main 2> /dev/null || ui_fail "git push to $team"
ada=$work/ada/team
sam=$work/sam/team
git clone -q "$team" "$ada" 2> /dev/null || ui_fail "git clone for Ada"
git clone -q "$team" "$sam" 2> /dev/null || ui_fail "git clone for Sam"
git -C "$sam" config user.name "Sam Other"
git -C "$sam" config user.email sam@example.invalid

export MITCAD_TEST_INPUT=$here/ui-scripts/edit-in-place-next-project.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --open "$ada/top.mitcad"

# Z's Edit in Place finished without a change: its lock is free, and Z went
# to the remote with the versions sent before.
wait_for '^Finish Edit in Place C[0-9]+: unchanged, saved; no undo step$' 240
for _ in $(seq 1 60); do
  git -C "$sam" pull -q 2> /dev/null
  [ -f "$sam/parts/Z.mitcad" ] && break
  sleep 0.5
done
[ -f "$sam/parts/Z.mitcad" ] || ui_fail "Z.mitcad did not reach the remote"
run_cli "Sam takes Z's edit lock" lock take "$sam/parts/Z.mitcad" --author "Sam Other <sam@example.invalid>"
echo "ok   Sam holds the edit lock of Z.mitcad"
: > "$work/sam-holds"

for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' "in a project the component's tab can be edited, or says who edits it"
ui_finish 'UI Edit in Place of the next component in a project'
