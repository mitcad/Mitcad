#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/Dialogs.cpp app/files/MainWindowOpenSave.cpp app/files/MainWindowAutosave.cpp app/files/Autosave.cpp
# check-all sources: core/model/src/file tools/cli tools/ui-scripts/save-folder-gone.mitcad-ui
# check-all sources: tools/ui-scripts/linked-design-part.json tools/ui-scripts/linked-design-holder.json
# Save after the design's folder was renamed outside MitCad while the design
# was open with unsaved changes (mitcad#7821, GitHub mitcad/Mitcad#2083), by
# the driver script tools/ui-scripts/save-folder-gone.mitcad-ui (its head says
# what each step checks). It runs twice, as the two go through different code
# before the write:
#   1. a design in no project (its file compared with the one opened);
#   2. the report's: an assembly whose linked design is missing, in a
#      subfolder of a project with version history (Save asks about a change
#      made outside MitCad there).
# Saving made the old folder again, wrote the design there and took the
# unsaved mark away.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb (see
# ui-test-lib.sh).
# Usage: tools/ui-save-folder-gone-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-save-folder-gone.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export GIT_CONFIG_GLOBAL=$work/gitconfig GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$HOME" "$MITCAD_PROJECTS_DIR" "$work/loose" "$work/kept"
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n' > "$GIT_CONFIG_GLOBAL"

cli() {
  "$CLI" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; }
}
cli run "$here/ui-scripts/linked-design-part.json" --save "$work/loose/bracket.mitcad"
cli project init "$shop" --author "$author"
mkdir -p "$shop/parts"
cli run "$here/ui-scripts/linked-design-part.json" --save "$shop/parts/part.mitcad"
# The holder made in the part's folder: the link is part.mitcad.
(cd "$shop/parts" && cli run "$here/ui-scripts/linked-design-holder.json" --save "$shop/parts/holder.mitcad") ||
  ui_fail "the assembly"
cli version save "$shop/parts/holder.mitcad" -m "The holder" --author "$author"
mv "$shop/parts/part.mitcad" "$work/part-away.mitcad" || ui_fail "the linked design moved away"

export MITCAD_TEST_AUTOSAVE_SECONDS=2
export MITCAD_TEST_INPUT=$here/ui-scripts/save-folder-gone.mitcad-ui
ui_start_display

# folder_gone name folder description: the script on that design.
folder_gone() {
  local moved=0 before
  export MITCAD_TEST_NAME=$1 MITCAD_TEST_FOLDER=$2 MITCAD_TEST_KEPT=$work/kept/$1.mitcad
  export MITCAD_TEST_RENAMED=$work/$1.renamed MITCAD_AUTOSAVE_DIR=$work/autosave-$1
  before=$(cksum < "$2/$1.mitcad")
  echo "--- $3"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$2/$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    if [ "$moved" = 0 ] && grep -q "^Autosaved $1[.]mitcad: " "$UI_LOG"; then
      mv "$2" "$2-renamed" || ui_fail "$3: the folder renamed"
      : > "$MITCAD_TEST_RENAMED"
      moved=1
    fi
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$3: the driver timed out"
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$3: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$3: the steps"
  [ ! -e "$2" ] || ui_fail "$3: the renamed folder was made again"
  [ "$(cksum < "$2-renamed/$1.mitcad")" = "$before" ] || ui_fail "$3: the file in the renamed folder was changed"
  python3 -I -c 'import json, sys
values = [p["value"] for p in json.load(open(sys.argv[1], encoding="utf-8"))["parameters"] if p["name"] == "Extra"]
sys.exit(values != [31])' "$MITCAD_TEST_KEPT" || ui_fail "$3: Save As left the change out"
  echo "ok   $3: only Save As wrote the design, with its change"
}

folder_gone bracket "$work/loose" "a design in no project"
folder_gone holder "$shop/parts" "an assembly of a project, its linked design missing"

ui_finish "UI save into a folder that is gone"
