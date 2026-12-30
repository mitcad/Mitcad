#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowMissingLinks.cpp app/files/MissingLinks.cpp app/files/MissingLinksDialog.cpp
# check-all sources: app/files/MainWindowMissingFiles.cpp app/files/MainWindowLinks.cpp app/files/LinkWatcher.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/files/IamMissingFiles.cpp
# check-all sources: core/model/src/document/link_paths.rs core/model/src/document/link_updates.rs
# check-all sources: core/model-api/src/components.rs core/vcs/src/projects tools/cli
# check-all sources: tools/ui-scripts/missing-links-locate.mitcad-ui tools/ui-scripts/missing-links-resolve.mitcad-ui
# check-all sources: tools/ui-scripts/missing-links-part.json tools/ui-scripts/missing-links-holder.json
# check-all sources: tools/ui-scripts/missing-links-shelf.json
# Linked designs whose files were renamed outside MitCad (mitcad#7826)
# through the real UI. A project with asm.mitcad, which links three designs
# of parts/, and the closed shelf.mitcad, which links two of them; parts/ is
# renamed to stock/ and a file in it too.
#   1. tools/ui-scripts/missing-links-locate.mitcad-ui: the Browser's
#      warnings, Locate Missing File... with the other design's link, Undo,
#      Redo and Save;
#   2. tools/ui-scripts/missing-links-resolve.mitcad-ui: the warnings after
#      reopening, Resolve Missing Links... with Search a Folder....
# Checked after them with the system's git: one version for each repair of
# the closed design, and its links.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh); Qt's own file dialogs, so that the paths can be typed.
# Usage: tools/ui-missing-links-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

# Outside the checkout, as tools/ui-projects-move-test.sh.
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-missing-links.XXXXXX")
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
project=$work/project
mkdir -p "$project/parts"
for part in pin plate nut; do
  project_cli run "$here/ui-scripts/missing-links-part.json" --save "$project/parts/$part.mitcad"
done
(cd "$project" && project_cli run "$here/ui-scripts/missing-links-holder.json" --save "$project/asm.mitcad" &&
  project_cli run "$here/ui-scripts/missing-links-shelf.json" --save "$project/shelf.mitcad") || exit 1
project_cli project create "$project" --author "$author"
mv "$project/parts" "$project/stock"
mv "$project/stock/pin.mitcad" "$project/stock/bolt.mitcad"
# Not named as a design: one that cannot be read stops the repair of the
# project's links, as it stops a move.
printf 'not a design\n' > "$project/stock/notes.txt"
repairs() { git -C "$project" log --format=%s main | sed -n '/^Repair links/p'; }

# run_script name what: the application with asm.mitcad and a driver script.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$project/asm.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$2: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$2: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "$2"
}

export MITCAD_TEST_WORK=$work
ui_start_display
run_script missing-links-locate 'Locate Missing File, undone and done again'
[[ $(repairs) == 'Repair links to stock/bolt.mitcad' ]] || ui_fail "the versions of the first repair: $(repairs)"
run_script missing-links-resolve 'Resolve Missing Links after reopening'
[[ $(repairs) == $'Repair links to 2 files\nRepair links to stock/bolt.mitcad' ]] ||
  ui_fail "the versions of the repairs: $(repairs)"
echo "ok   one version for each repair of the closed design"
if grep -q '"parts/' "$project/shelf.mitcad" "$project/asm.mitcad"; then
  ui_fail "a link still names the renamed folder"
fi
[[ -z $(git -C "$project" status --porcelain shelf.mitcad) ]] || ui_fail "the repaired design is in no version"
echo "ok   every link names the files where they are"
ui_finish 'UI missing links'
