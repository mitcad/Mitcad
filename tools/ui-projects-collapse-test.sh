#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/framework/TestDriver.cpp app/framework/AppSettings.cpp
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/projects.rs tools/cli
# Collapse All in the Projects panel and the folded folders kept
# (mitcad#2619, GitHub mitcad/Mitcad#691) through the real UI, by the shared
# driver scripts tools/ui-scripts/projects-collapse*.mitcad-ui. Two Local
# projects of the projects folder with folders three and four levels deep;
# in the Floating layout, then in the Docked one, each on a fresh settings
# profile:
#   1. A fresh profile has every folder open. Collapse All on a project's
#      row keeps it open with its top-level folders and root files in sight
#      and folds every folder below it; a folder opened again shows its
#      folders still folded; the other project keeps its state. Collapse
#      All on a folder's row folds it and its folders, also one under a
#      closed folder, and leaves its parent and siblings as they were. The
#      panel hidden and shown again (a read) keeps all that.
#   2. After a restart the folds are still there, and the folders opened by
#      hand since are still open.
# The panel lists the open projects only (mitcad#2469): each start opens a
# design of each project, Shop's first.
# Nothing of the projects changes (their files and history are checked).
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-projects-collapse-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-projects-collapse.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects

cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; exit 1; }
}

# make_project name design...: the designs (paths in the project) written,
# then the folder made a project with them.
make_project() {
  local dir=$MITCAD_PROJECTS_DIR/$1 design
  shift
  for design in "$@"; do
    mkdir -p "$(dirname "$dir/$design")"
    cli run "$work/block.json" --save "$dir/$design"
  done
  cli project create "$dir" --author "$author"
  echo "ok   the project $(basename "$dir") is made"
}

# The projects' files and history, to see that nothing of them changed;
# not this computer's own state of a project (.mitcad/local, outside its
# versions), where opening a design records it as the one opened last.
snapshot() {
  local name
  for name in Shop Yard; do
    (cd "$MITCAD_PROJECTS_DIR/$name" &&
      find . \( -path ./.git -o -path ./.mitcad/local \) -prune -o -type f -print | sort &&
      git log --format=%H && git status --porcelain)
  done
}

# fresh_profile: the settings as a first start has them, the panel shown.
fresh_profile() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[projects]\npanel=true\npanelTopBar=true\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# run_script description script chrome: one start of MitCad with a driver
# script, which ends it. The panel lists the open projects only
# (mitcad#2469): Shop's plate opens here, the scripts open Yard's gate in a
# second tab.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  UI_MARK=0 # a new log
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$3" --open "$MITCAD_PROJECTS_DIR/Shop/plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the steps"
}

echo "--- Two projects with nested folders"
mkdir -p "$MITCAD_PROJECTS_DIR"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"
make_project Shop plate.mitcad frame/posts/post.mitcad frame/rails/ends/cap.mitcad parts/small/pin.mitcad
printf 'notes\n' > "$MITCAD_PROJECTS_DIR/Shop/notes.txt"
make_project Yard gates/gate.mitcad posts/bases/base.mitcad posts/caps/round/tops/top.mitcad
before=$(snapshot)

ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome: Collapse All on a project and on a folder, then a restart"
  fresh_profile
  run_script "$chrome" projects-collapse.mitcad-ui "$chrome"
  grep -q '^foldedFolders=' "$UI_CONFIG/Mitcad/Mitcad.conf" ||
    { ui_fail "$chrome: the folds are not in the settings"; exit 1; }
  echo "ok   $chrome: the folds are kept in the settings"
  run_script "$chrome after a restart" projects-collapse-restart.mitcad-ui "$chrome"
done

[ "$(snapshot)" = "$before" ] || { ui_fail "the projects changed"; exit 1; }
echo "ok   only the view changed: the projects' files and history are as they were"

ui_finish 'UI projects collapse'
