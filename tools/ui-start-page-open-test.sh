#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/projects/MainWindowProjectsPanel.cpp app/framework/Ribbon.cpp
# check-all sources: tools/ui-scripts/start-page-open.mitcad-ui tools/ui-scripts/start-page-open-card.mitcad-ui
# check-all sources: tools/ui-scripts/start-page-open-two.mitcad-ui app/files/RecentDesigns.cpp tools/cli
# check-all sources: tools/ui-scripts/start-page-menu.mitcad-ui app/framework/KeptCallback.hpp app/framework/Dialogs.cpp
# New Design and a recent design's card on the Start page show their design
# (mitcad#3565, GitHub mitcad/Mitcad#1205), as
# tools/ui-windows-start-page-open-test.ps1 on Windows: two designs that
# mitcad-cli makes, in the recent list of a new user's settings (written
# before the first start), then MitCad on the Start tab: Floating in German
# (New Design first, then a card first,
# start-page-open.mitcad-ui and start-page-open-card.mitcad-ui) and Docked
# in English (start-page-open.mitcad-ui); then two recent designs
# double-clicked, each chosen again, a tab closed and the last design
# closed, Floating in German and Docked (start-page-open-two.mitcad-ui,
# mitcad#3821, GitHub mitcad/Mitcad#1308). Last, a card's context menu after
# coming back to the Start page, the cards made again while it is open,
# Floating and Docked in English (start-page-menu.mitcad-ui, mitcad#7207).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-open-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-start-page-open.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
for name in a b; do
  "$cli" run "$here/ui-scripts/start-page.json" --save "$work/open-$name.mitcad" || exit 1
done
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
ui_start_display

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
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$name: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: done' "$name: the steps"
}

# The recent designs, open-b the newest; every other setting stays as a new
# user has it.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[General]\nrecentFiles=%s, %s\n' "$work/open-b.mitcad" "$work/open-a.mitcad" > "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_START_PAGE=1
run_script floating start-page-open.mitcad-ui --chrome=floating --language de
ui_expect_log 'Start page chosen: Neue Konstruktion' 'Floating, German: New Design (Neue Konstruktion) chosen'
ui_expect_log 'Start page chosen: open open-a.mitcad' 'Floating, German: a recent design chosen'
run_script card start-page-open-card.mitcad-ui --chrome=floating --language de
ui_expect_log 'Start page chosen: open open-b.mitcad' 'Floating, German: a recent design at launch'
if ui_layout_part docked; then
  run_script docked start-page-open.mitcad-ui --chrome=docked
  ui_expect_log 'Start page chosen: New Design' 'Docked: New Design chosen'
fi
# The reporter's sequence (mitcad#3821, GitHub mitcad/Mitcad#1308): two
# designs from Recent designs, each chosen again, their tabs closed.
run_script two start-page-open-two.mitcad-ui --chrome=floating --language de
ui_expect_log 'Start page left by an open of the design' 'Floating, German: a design chosen again shows its tab'
ui_expect_log 'Last design closed: Start page' 'Floating, German: the last design closed to the Start page'
if ui_layout_part docked; then
  run_script docked-two start-page-open-two.mitcad-ui --chrome=docked
  ui_expect_log 'Start page left by an open of the design' 'Docked: a design chosen again shows its tab'
fi
# A card's menu kept through the cards made again under it (mitcad#7207);
# Qt's file dialog for Save As, a design of its own for each run.
export MITCAD_TEST_DESIGN=new-floating
run_script menu start-page-menu.mitcad-ui --chrome=floating --no-native-dialogs
ui_expect_log 'Start page pinned: open-a.mitcad' 'Floating: Pin of the menu whose card is gone'
ui_expect_log 'Start page removed: new-floating.mitcad' 'Floating: Remove from List of the menu whose card is gone'
if ui_layout_part docked; then
  export MITCAD_TEST_DESIGN=new-docked
  run_script docked-menu start-page-menu.mitcad-ui --chrome=docked --no-native-dialogs
  ui_expect_log 'Start page chosen: open open-b.mitcad' 'Docked: Open of the menu whose card is gone'
fi
ui_finish 'UI Start page New Design and recent designs'
