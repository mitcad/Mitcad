#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowDesignCopy.cpp app/files/MainWindowVersions.cpp
# check-all sources: core/model/src/document/link_copies.rs core/model/src/file core/vcs core/ffi/src/vcs.rs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/projects-move.mitcad-ui
# A design moved to another project in the Projects panel (mitcad#6695,
# cloud report #2442) through the real UI, by the driver script
# tools/ui-scripts/projects-move.mitcad-ui, on two Local projects open in
# two tabs: the menu entry, a folder's drag refused, a design dragged onto a
# folder of the other project with the design it links brought along, and
# the open design dragged, which closes. Checked after it with the system's
# git: one version in each project for each move.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-projects-move-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

# Outside the checkout, as tools/ui-projects-open-test.sh.
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-projects-move.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author='Ada Tester <ada@example.invalid>'
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
project_cli() {
  "$cli" "$@" >> "$work/setup.log" 2>&1 || { cat "$work/setup.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
alpha=$work/Alpha
beta=$work/Beta
mkdir -p "$alpha/parts" "$beta/sub"
for design in "$alpha/base" "$beta/gate" "$beta/sub/plate"; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$design.mitcad"
done
printf '[{"cmd": "insert_component", "path": "../base.mitcad"}]\n' > "$work/arm.json"
# The project first, so that the link out of parts/ is followed.
project_cli project create "$beta" --author "$author"
project_cli project create "$alpha" --author "$author"
(cd "$alpha/parts" && project_cli run "$work/arm.json" --save "$alpha/parts/arm.mitcad") || exit 1
project_cli version save "$alpha/parts/arm.mitcad" -m "Add the arm" --author "$author"
alpha_before=$(git -C "$alpha" rev-list --count main)
beta_before=$(git -C "$beta" rev-list --count main)
echo "ok   Alpha and Beta are made"

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/projects-move.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$alpha/base.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

[[ $(git -C "$alpha" log -2 --format=%s main) == $'Delete base.mitcad\nDelete parts/arm.mitcad' &&
   $(git -C "$alpha" rev-list --count main) -eq $((alpha_before + 2)) ]] ||
  ui_fail "Alpha's versions are $(git -C "$alpha" log --format=%s main)"
[[ $(git -C "$beta" log -2 --format=%s main) == \
   $'Add base.mitcad: moved from another project\nAdd sub/arm.mitcad: moved from another project' &&
   $(git -C "$beta" rev-list --count main) -eq $((beta_before + 2)) ]] ||
  ui_fail "Beta's versions are $(git -C "$beta" log --format=%s main)"
echo "ok   one version in each project for each move"
[[ ! -e $alpha/base.mitcad && ! -e $alpha/parts/arm.mitcad ]] || ui_fail "a moved design is still in Alpha"
for design in base sub/arm parts/base; do
  [[ -f $beta/$design.mitcad ]] || ui_fail "$design is not in Beta"
done
[[ -z $(git -C "$beta" status --porcelain) ]] || ui_fail "a file of a move is in no version of Beta"
echo "ok   the designs are only in Beta, the linked one came along"

ui_finish "UI projects move test"
