#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartBrowser.cpp app/files/StartCardDrag.hpp app/MainWindowStart.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp app/projects/ProjectBrowserData.cpp app/projects/ProjectsTree.cpp
# check-all sources: core/vcs core/ffi/src/projects.rs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-files.mitcad-ui
# A project's other files and its folders in the Start page's Tree
# (mitcad#7844) through the real UI, the input script
# tools/ui-scripts/start-page-files.mitcad-ui, on one Local project of the
# projects folder, Shop: its other files listed with their type's icon, also
# in a folder without a design, opened, added, renamed, dragged to a folder
# and deleted, a folder with an open design dragged to another; cancelled
# and refused ones change nothing. Checked after it with the system's git:
# five versions, one for each change made, and nothing outside them but
# notes.txt, which the last step deletes outside MitCad and then clicks.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-files-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-files.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
long="$shop/Machine housings and covers/Second stage with the drive shaft"
mkdir -p "$shop/docs" "$shop/parts/sub" "$long" "$work/outside"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
for design in plate parts/gear parts/sub/pin; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$shop/$design.mitcad"
done
project_cli project create "$shop" --author "$author"
printf 'notes of the shop\n' > "$shop/notes.txt"
printf '%%PDF-1.4 not really a datasheet\n' > "$shop/docs/datasheet.pdf"
printf 'notes of the parts\n' > "$shop/parts/notes.txt"
printf 'the cover\n' > "$long/cover.txt"
project_cli project record "$shop" --author "$author"
printf 'the drive\n' > "$work/outside/spec.txt"
before=$(git -C "$shop" rev-list --count main)
echo "ok   the project is made"
ui_start_display

export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-files.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; }
ui_expect_log 'TestDriver: done' 'the steps'

# One version for each change, none for what was cancelled or refused.
subjects=$(git -C "$shop" log --format=%s "-$(($(git -C "$shop" rev-list --count main) - before))" main)
wanted=$'Delete parts/drive.txt\nMove parts/sub to docs/sub\nMove docs/drive.txt to parts/drive.txt\nMove docs/spec.txt to docs/drive.txt\nAdd docs/spec.txt'
[[ $subjects == "$wanted" ]] || ui_fail "Shop's new versions are $subjects"
echo "ok   one version for each of the five changes"
# notes.txt is deleted outside MitCad by the last step.
[[ $(git -C "$shop" status --porcelain) == ' D notes.txt' ]] ||
  ui_fail "a file is in no version: $(git -C "$shop" status --porcelain)"
[[ -f $shop/parts/notes.txt && -f $shop/docs/datasheet.pdf && -f $shop/docs/sub/pin.mitcad ]] ||
  ui_fail 'a file is not where it belongs'
[[ ! -e $shop/docs/spec.txt && ! -e $shop/docs/drive.txt && ! -e $shop/parts/drive.txt && ! -e $shop/parts/sub ]] ||
  ui_fail 'a file or folder is still where it was'
[[ -f $work/outside/spec.txt ]] || ui_fail 'the added file is gone from where it came from'
echo "ok   every file in its place"
ui_finish 'UI Start page: a project'"'"'s other files opened, added, renamed, moved and deleted in Tree, a folder moved with its open design'
