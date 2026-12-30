#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/RecentDesigns.cpp app/framework/AppSettings.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverDocks.cpp core/vcs
# check-all sources: core/ffi/src/vcs.rs core/ffi/src/projects.rs tools/cli
# Show Previews in the Projects panel (mitcad#7411, GitHub
# mitcad/Mitcad#2031) through the real UI, by the driver scripts
# tools/ui-scripts/projects-previews*.mitcad-ui, on a Local project with two
# designs that were never saved in MitCad here:
#   1. Floating: turned on in the panel's Projects menu, both designs show
#      no preview at the previews' row height. Saving one shows its preview:
#      no row moves and the selection stays. Off gives the rows' old places
#      back.
#   2. After a restart it is still on, with the preview.
#   3. Docked: the same in the dock and in the dock floated.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-projects-previews-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-projects-previews.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
export MITCAD_THUMBNAIL_DIR=$work/thumbnails
shop=$MITCAD_PROJECTS_DIR/Shop

cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; exit 1; }
}

# run_script description script chrome: one start of MitCad with a driver
# script, which ends it; plate is open (the panel lists the open projects
# only, mitcad#2469).
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  UI_MARK=0 # a new log
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$3" --open "$shop/plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the steps"
}

# places design part: the heights (y) logged for a design's row before Show
# Previews was first turned on (part 0), while it was on (1), after it was
# turned off (2), and so on.
places() {
  awk -v row="Projects row Shop/$1.mitcad at " -v wanted="$2" '
    /^Projects panel: previews (on|off)$/ { part++ }
    index($0, row) == 1 && part + 0 == wanted + 0 { sub(/.*,/, ""); print }' "$UI_LOG"
}

# expect_pitch what base plate: the two design rows, one under the other,
# are at least a preview's height apart.
expect_pitch() {
  [ -n "$2" ] && [ -n "$3" ] && [ $(($3 - $2)) -ge 48 ] ||
    { ui_fail "$1: the rows are at ${2:-?} and ${3:-?}, not a preview's height apart"; exit 1; }
  echo "ok   $1: the design rows have the previews' height ($(($3 - $2)) px)"
}

echo "--- A project with two designs never saved here"
mkdir -p "$MITCAD_PROJECTS_DIR"
cli project create "$shop" --author "Ada Tester <ada@example.invalid>" --design plate.mitcad
cli project new-design "$shop" base.mitcad
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"

ui_start_display

echo "--- 1. Floating: on, a save, off and on again"
run_script "floating" projects-previews.mitcad-ui floating
expect_pitch "on" "$(places base 1 | tail -1)" "$(places plate 1 | tail -1)"
for design in base plate; do
  [ "$(places "$design" 1 | sort -u | wc -l)" = 1 ] ||
    { ui_fail "the row of $design moved while its previews showed: $(places "$design" 1 | tr '\n' ' ')"; exit 1; }
  before=$(places "$design" 0 | tail -1)
  after=$(places "$design" 2 | tail -1)
  [ -n "$before" ] && [ "$before" = "$after" ] ||
    { ui_fail "off again, the row of $design is at ${after:-?}, not at ${before:-?}"; exit 1; }
done
echo "ok   the save moved no row, and off gives the old places back"

echo "--- 2. Kept after a restart"
run_script "after a restart" projects-previews-restart.mitcad-ui floating

echo "--- 3. Docked, and the dock floated"
if ui_layout_part docked; then
  run_script "docked" projects-previews-docked.mitcad-ui docked
  expect_pitch "the dock floated" "$(places base 0 | tail -1)" "$(places plate 0 | tail -1)"
fi

ui_finish 'UI projects previews'
