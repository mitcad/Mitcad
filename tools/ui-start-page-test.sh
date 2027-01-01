#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartBackdrop.cpp app/files/RecentDesigns.cpp app/MainWindowStart.cpp app/main.cpp
# check-all sources: app/framework/Ribbon.cpp app/files/MainWindowFiles.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/files/StartCardLayout.cpp
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-fixture.mitcad-ui
# check-all sources: tools/ui-scripts/start-page.mitcad-ui tools/ui-scripts/start-page-off.mitcad-ui
# check-all sources: app/files/StartBrowser.cpp app/projects/ProjectBrowserData.cpp app/projects/ProjectsTree.cpp
# check-all sources: app/MainWindowStart.cpp core/vcs core/ffi/src/projects.rs
# check-all sources: app/files/StartResources.cpp tools/ui-scripts/start-page-actions.mitcad-ui
# check-all sources: app/report/ReportCenter.cpp tools/ui-scripts/start-page-show-in-folder.mitcad-ui
# The Start tab (mitcad#1258, GitHub mitcad/Mitcad#125) through the real UI,
# the shared input scripts tools/ui-scripts/start-page*.mitcad-ui (also run
# by tools/ui-windows-start-page-test.ps1 and tools/ui-macos-start-page-test.sh)
# on three designs that mitcad-cli makes (tools/ui-scripts/start-page.json)
# and two projects of the projects folder for the page's project browser
# (mitcad#1301): Shop (Local) with plate at its top, parts/gear and
# parts/sub/pin, and Team (Cloud: a bare repository in a folder stands in
# for the cloud, no network; its display name Team) with bolts/hex-bolt; in
# five starts of MitCad:
#   1. start-page-fixture: the three opened, changed and saved one after
#      another (each save writes its preview), the page off at launch
#      (a file opens, and MITCAD_START_PAGE=0 as in every UI test);
#   2. start-page, with MITCAD_START_PAGE=1: the Start tab at launch with
#      the three designs and their previews, a right click on a card shows
#      the card's menu alone and one on the page's background none, never
#      the 3D view's (mitcad#2991), a card opens its design, the 3D view's
#      own menu shows again with the design, the star pins and the Pinned
#      filter and the search filter the list, no Show start page at launch
#      on the page (mitcad#2344) and a kept "off" written; the projects:
#      Shop, its folder and sub-folder and
#      back up by the breadcrumb, the search finds Team's design with its
#      project and folder, a project's card opens its design, which joins
#      Recent; New Design gives an empty design in the default units
#      (inches, set by the fixture);
#   3. start-page-off, MITCAD_START_PAGE=1 again: the kept "off" is not
#      read, MitCad starts on the Start tab all the same; the quick
#      actions' tiles, as in 4 (Docked in ui-start-page-docked);
#   4. start-page-actions, Floating: the quick actions' tiles read as their
#      commands' names (Open…, Open Project…, Import…), New Design as the
#      page's own (mitcad#5913).
#   5. start-page-show-in-folder, start-a.mitcad's file moved away first: a
#      card's Show in Folder (mitcad#5998) opens the folder of a design on
#      this computer and is off on the card of the recent design whose file
#      is gone (found by the search, as the fourth card is below the fold);
#      then the menus of the project Shop, with Remove from List's tooltip,
#      and of its folder parts (mitcad#6695).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
for name in a b c; do
  "$cli" run "$here/ui-scripts/start-page.json" --save "$work/start-$name.mitcad" || exit 1
done

# The two projects (as tools/ui-open-from-project-test.sh makes them).
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
team=$MITCAD_PROJECTS_DIR/Team
mkdir -p "$MITCAD_PROJECTS_DIR" "$work/remotes"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
project_cli project init "$shop" --author "$author"
mkdir -p "$shop/parts/sub"
for design in plate parts/gear parts/sub/pin; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$shop/$design.mitcad"
  project_cli version save "$shop/$design.mitcad" -m "Add $design" --author "$author"
done
git init -q --bare "$work/remotes/team.git"
project_cli project create "$team" --author "$author" --url "$work/remotes/team.git"
mkdir -p "$team/bolts"
project_cli run "$here/ui-scripts/start-page.json" --save "$team/bolts/hex-bolt.mitcad"
project_cli version save "$team/bolts/hex-bolt.mitcad" -m "Add the bolt" --author "$author"
project_cli project settings "$team" --set '{"local": {"name": "Team"}}' --author "$author"
echo "ok   the projects are made"
ui_start_display

# run_script <name> <script> [app arguments...]: one start of MitCad with
# the shared steps; the app ends with them.
run_script() {
  local name=$1 script=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; }
  ui_expect_log 'TestDriver: done' "$name: the steps"
}

run_script fixture start-page-fixture.mitcad-ui --open "$work/start-a.mitcad"
for name in a b c; do
  ui_expect_log "Design preview saved: start-$name.mitcad (" "start-$name.mitcad saved with its preview"
done

export MITCAD_START_PAGE=1
run_script start start-page.mitcad-ui
ui_expect_log 'Start page at launch: shown' 'the Start tab at launch'
ui_expect_log 'Start page recent designs (all): start-c.mitcad (preview) | start-b.mitcad (preview) | start-a.mitcad (preview)' \
  'the three designs with their previews, newest first'
ui_expect_log 'Start page pinned: start-b.mitcad' 'the star pins a design'
ui_expect_log 'Start page recent designs (pinned): start-b.mitcad (preview)' 'Pinned shows the pinned design alone'
ui_expect_log 'Context menu: Open | Pin | Show in Folder | Version History… (off) | Remove from List' 'a card'"'"'s right click shows the card'"'"'s menu'
ui_expect_log 'Start page search results: 1 (start-a.mitcad)' 'the search finds a recent design'
ui_expect_log 'Start page projects: Shop (local) | Team (cloud)' 'the projects in the left column'
ui_expect_log 'Start page place: Shop/parts/sub/ (0 folders, 1 designs)' 'a project'"'"'s folder and its sub-folder'
ui_expect_log 'Start page crumb Shop at ' 'the breadcrumb'
ui_expect_log 'Start page search results: 1 (Team/bolts/hex-bolt.mitcad)' 'the search finds a design of the other project'
ui_expect_log 'Start page search result: Team/bolts/hex-bolt.mitcad (Team / bolts)' 'with its project and folder'
ui_expect_log 'Start page chosen: open gear.mitcad' 'a project'"'"'s card opens its design'
ui_expect_log 'Start page recent designs (all): gear.mitcad (no preview) | start-c.mitcad (preview)' \
  'the project'"'"'s design joined Recent'
ui_expect_log 'Start page chosen: open start-c.mitcad' 'a card opens its design'
ui_expect_log 'TestDriver: setting start/showAtLaunch = false' 'a kept Show start page at launch off written'
ui_expect_log 'New design in in' 'New Design: an empty design in the default units'

# One start in each run, in that run's default layout (ui_start_app): the
# Docked run reads the quick actions' tiles and the way from the page to the
# Solid tab Docked.
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  run_script "off, $layout" start-page-off.mitcad-ui
  ui_expect_log 'Start page at launch: shown' 'a kept off is not read: the Start tab at launch'
done

# The quick actions' names in Floating (mitcad#5913): their commands', New
# Design the page's own. Docked, start-page-off's steps read them.
if ui_layout_pass floating; then
  run_script actions start-page-actions.mitcad-ui --chrome=floating
fi

# A card's Show in Folder (mitcad#5998): on for a design on this computer,
# which opens its folder; off for a recent design whose file is gone (moved
# away here, so the recent list still names it).
mv "$work/start-a.mitcad" "$work/start-a.moved" || ui_fail 'start-a.mitcad moved away'
run_script show-in-folder start-page-show-in-folder.mitcad-ui
ui_expect_log 'Start page: show in folder start-b.mitcad' 'Show in Folder on a design card'
if grep -qE "^Open URL \(test, not opened\): file:///.*/$(basename "$work")\$" "$UI_LOG"; then
  echo "ok   it opens the folder that holds the design"
else
  ui_fail 'it opens the folder that holds the design'
fi
ui_expect_log 'Context menu: Open (off) | Pin | Show in Folder (off) | Version History… (off) | Remove from List' \
  'Show in Folder off for a recent design whose file is gone'
ui_expect_log 'Context menu tooltip: Remove from List: Takes the project off this list; its folder and designs stay on this computer' \
  'a project'"'"'s Remove from List says what it does (mitcad#6695)'
ui_expect_log 'Context menu: New Folder… | Rename… | Delete' 'a project folder'"'"'s menu has Rename… and Delete'
ui_finish 'UI Start tab: recent designs with previews, pins, the projects'"'"' browser and its search, New Design, the quick actions named by their commands, a card'"'"'s Show in Folder and the Start page at every launch'
