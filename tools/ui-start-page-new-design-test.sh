#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowStart.cpp app/framework/Ribbon.cpp app/projects/MainWindowProjectsPanel.cpp
# check-all sources: app/projects/ProjectsPanel.cpp app/files/StartPage.cpp app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/start-page-new-design.mitcad-ui tools/cli
# New Design and Ctrl+N on the Start page after several returns to it in a
# project session (mitcad#5067, MitCad Cloud report 1947: the page stayed
# and nothing could be seen), through the real UI, by the shared driver
# script tools/ui-scripts/start-page-new-design.mitcad-ui (the Windows
# counterpart is tools/ui-windows-start-page-new-design-test.ps1). A Local
# project of the projects folder with Design1 and Design2; Design1 opens at
# the start. In the Floating layout, then in the Docked one: Design2 opened
# in a tab of its own, four returns to the page with Home each left by a
# recent design's card, then New Design on the page and Ctrl+N there: each
# leaves the page and shows the proposed name Design3 in an editor in sight
# in the Projects panel; Esc makes nothing, a typed name makes Bracket.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-start-page-new-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-new-design.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"

cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; exit 1; }
}

# fresh_project layout: the project Shop as the script expects it, Design1
# and Design2, in a projects folder of that layout's own (the Docked run
# gets no Bracket of the Floating one).
fresh_project() {
  local shop=$work/$1/projects/Shop name
  mkdir -p "$shop"
  for name in Design1 Design2; do
    cli run "$work/block.json" --save "$shop/$name.mitcad"
  done
  cli project create "$shop" --author "$author"
  echo "ok   the project for $1 is made"
}

# fresh_profile: the settings as a first start has them, the Projects panel
# shown (mitcad#1020: hidden until the user turns it on); a design opens in
# a tab of its own (the default).
fresh_profile() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[projects]\npanel=true\npanelTopBar=true\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# run_script layout: one start of MitCad with the driver script, which ends
# it, on that layout's own project.
run_script() {
  local shop=$work/$1/projects/Shop
  export MITCAD_PROJECTS_DIR=$work/$1/projects
  export MITCAD_TEST_SHOP=$shop
  export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-new-design.mitcad-ui
  UI_MARK=0 # a new log
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$1" --open "$shop/Design1.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 80 "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { tail -n 80 "$UI_LOG" >&2; ui_fail "$1: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: done' "$1: the steps"
  [ -f "$shop/Bracket.mitcad" ] || { ui_fail "$1: Bracket.mitcad is not in the project"; exit 1; }
  [ -f "$shop/Design3.mitcad" ] && { ui_fail "$1: Esc made Design3.mitcad"; exit 1; }
  echo "ok   $1: New Design and Ctrl+N left the page, Bracket made"
}

printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"

ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome: returns to the Start page, then New Design and Ctrl+N there"
  fresh_project "$chrome"
  fresh_profile
  run_script "$chrome"
done

ui_finish 'UI Start page New Design after returns in a project'
