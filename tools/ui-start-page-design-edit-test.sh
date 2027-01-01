#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp core/vcs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-design-edit.mitcad-ui
# A project design card's Rename… and Delete on the Start page
# (mitcad#5673) through the real UI, the input script
# tools/ui-scripts/start-page-design-edit.mitcad-ui, on one Local project of
# the projects folder, Shop, with plate and bracket at its top and
# parts/gear, the Start page at launch: plate pinned from its card's menu
# (Open | Pin | Show in Folder | Version History… | Rename… | Move to
# Project… | Delete), its Show in Folder
# opening Shop, the folder that holds it (mitcad#5998), renamed after two
# refused names (one not a file's, one there already) to base-plate as a
# new version with its pin, then deleted after the question as a new
# version. Last, bracket's card is clicked while its rename to bracket-2
# still runs: the renamed design opens (mitcad#8188).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-design-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-design-edit.XXXXXX") || exit 2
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
for design in plate bracket parts/gear; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$shop/$design.mitcad"
  project_cli version save "$shop/$design.mitcad" -m "Add $design" --author "$author"
done
versions_before=$(git -C "$shop" log --oneline | wc -l)
echo "ok   the project is made"
ui_start_display

export MITCAD_START_PAGE=1
export MITCAD_TEST_VERSION_DELAY_MS=move=1500
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-design-edit.mitcad-ui
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; }
ui_expect_log 'TestDriver: done' 'the steps'
ui_expect_log 'Context menu: Open | Pin | Show in Folder | Version History… | Rename… | Move to Project… | Delete' 'a local project design card offers Rename… and Delete'
ui_expect_log 'Start page: show in folder Shop/plate.mitcad' 'Show in Folder on a project design card'
ui_expect_log 'Start page rename refused: the name "a:b"' 'a name that cannot be a file'"'"'s is refused'
ui_expect_log 'Projects panel: move refused (exists): ' 'a name there already is refused by the project'
ui_expect_log 'Start page renamed: Shop/plate.mitcad to base-plate.mitcad' 'the design renamed as a new version'
ui_expect_log 'Context menu: Open | Unpin | Show in Folder | Version History… | Rename… | Move to Project… | Delete' 'the renamed design keeps its pin'
ui_expect_log 'Start page deleted: Shop/base-plate.mitcad' 'the design deleted as a new version'
[[ -f $shop/base-plate.mitcad || -f $shop/plate.mitcad ]] && ui_fail 'the deleted design is still in the project'
[[ -f $shop/bracket-2.mitcad && ! -e $shop/bracket.mitcad ]] || ui_fail 'bracket is not bracket-2'
versions_after=$(git -C "$shop" log --oneline | wc -l)
[[ $versions_after -eq $((versions_before + 3)) ]] ||
  ui_fail "the renames and the delete are versions of their own ($versions_before versions before, $versions_after after)"
ui_finish 'UI Start page: a project design card'"'"'s Rename… and Delete'
