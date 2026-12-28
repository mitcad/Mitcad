#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp app/projects/PickerNewFolder.cpp core/vcs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-new-folder.mitcad-ui
# The Start page project view's New Folder… (mitcad#5961) through the real
# UI, the input script tools/ui-scripts/start-page-new-folder.mitcad-ui, on
# one Local project of the projects folder, Shop, with plate at its top and
# parts/gear, the Start page at launch: in Cards a folder button's menu and
# the place row's button (after two refused names: one not a file's, one
# there already), in Tree a folder row's menu, the button in the selected
# folder and the project's top row's menu; each folder a new version, shown
# at once and selected in Tree.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-new-folder-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-new-folder.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work

# The project (as tools/ui-start-page-tree-test.sh makes Shop).
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$MITCAD_PROJECTS_DIR"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
project_cli project init "$shop" --author "$author"
mkdir -p "$shop/parts"
for design in plate parts/gear; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$shop/$design.mitcad"
  project_cli version save "$shop/$design.mitcad" -m "Add $design" --author "$author"
done
versions_before=$(git -C "$shop" log --oneline | wc -l)
echo "ok   the project is made"
ui_start_display

export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-new-folder.mitcad-ui
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; }
ui_expect_log 'TestDriver: done' 'the steps'
ui_expect_log 'Context menu: New Folder… | Rename… | Delete' 'a folder button and a tree row offer New Folder…'
ui_expect_log 'Start page folder made: Shop/parts/New Folder/' 'a folder button'"'"'s New Folder… makes the folder in it'
ui_expect_log 'Start page new folder refused: the name "a:b"' 'a name that cannot be a file'"'"'s is refused'
ui_expect_log 'Projects panel: create_folder refused (exists): ' 'a name there already is refused by the project'
ui_expect_log 'Start page folder made: Shop/drawings/' 'the button makes the folder in the folder shown'
ui_expect_log 'Start page folder made: Shop/parts/New Folder 2/' 'a tree row'"'"'s New Folder… proposes a free name'
ui_expect_log 'Start page folder made: Shop/parts/New Folder 2/inner/' 'the button makes it in the folder selected in Tree'
ui_expect_log 'Start page folder made: Shop/top/' 'the top row makes it at the project'"'"'s top'
for folder in "parts/New Folder" drawings "parts/New Folder 2" "parts/New Folder 2/inner" top; do
  [[ -d $shop/$folder ]] || ui_fail "the folder $folder is not in the project"
done
[[ -e $shop/parts/a:b || -e $shop/a:b ]] && ui_fail 'a refused name made a folder'
versions_after=$(git -C "$shop" log --oneline | wc -l)
[[ $versions_after -eq $((versions_before + 5)) ]] ||
  ui_fail "each new folder is a version of its own ($versions_before versions before, $versions_after after)"
ui_finish 'UI Start page: New Folder… in the project view'
