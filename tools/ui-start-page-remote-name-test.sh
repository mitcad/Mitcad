#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartGroups.cpp app/cloud/SpaceData.cpp
# check-all sources: app/projects/ProjectsTree.cpp app/files/CloudAddress.cpp app/MainWindowStart.cpp tools/cli
# The Start page in the Docked layout with a project made from a git
# remote whose name was never set (mitcad#5502), through the real UI: a
# bare repository in a folder stands in for the remote (no network), the
# project Icons made from it in the projects folder as the icon review made
# its project, fresh preferences (MitCad Cloud off, its card shown, the
# service at a local address where nothing answers), the tests' window:
#   1. the Projects group's row reads the project's folder name, Icons,
#      with the git-remote icon and its words, never the remote's path (its
#      tooltip's line);
#   2. the page fits the Docked layout's view: no vertical scroll (the
#      right column fitted to it: the cloud card's rows left out, then the
#      Resources' lines if still needed).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-remote-name-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

# The project and its remote in the test's own data folder, which
# ui_cleanup removes.
WORK=$UI_DATA/remote-name
mkdir -p "$WORK/projects" "$WORK/remotes"
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$WORK/projects
project_cli() {
  "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log" >&2; ui_fail "mitcad-cli $*"; }
}
git init -q --bare "$WORK/remotes/icons.git" || ui_fail "git init --bare"
project_cli project create "$MITCAD_PROJECTS_DIR/Icons" --author "$author" --url "$WORK/remotes/icons.git"
echo "ok   the project Icons is made from its remote"

export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=http://127.0.0.1:9 MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER=true
# The preference itself decides, not the test hook (cloud/CloudConsent.hpp).
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
ui_start_display
if ui_layout_part docked; then
  ui_start_app --ui=qt --no-mcp --chrome=docked

  ui_expect_log 'Start page at launch: shown' 'the Start page at launch'
  ui_expect_log 'Start page projects: Icons (cloud)' 'the project listed by its folder'"'"'s name'
  ui_expect_log 'Start page project text Icons: git-remote, Versions also in a git remote' \
    'the Projects row reads Icons, with the git-remote icon and its words'
  if grep -E '^Start page (projects|project text) .*icons\.git' "$UI_LOG" > /dev/null; then
    ui_fail "the remote's path is shown as the project's name"
  fi
  echo "ok   the remote's path is not the project's name"
  ui_expect_log 'Start page cloud: off' 'the cloud card shows the cloud off'
  ui_expect_log 'Start page vertical scroll: ' 'the page'"'"'s scroll range logged'
  ui_sync
  # The last range logged, once the right column is fitted (a few layout
  # passes after the page shows).
  last=""
  for _ in $(seq 1 25); do
    last=$(grep -F 'Start page vertical scroll: ' "$UI_LOG" | tail -1)
    [ "$last" = 'Start page vertical scroll: none' ] && break
    sleep 0.2
  done
  if [ "$last" != 'Start page vertical scroll: none' ]; then
    grep -E '^Start page (resources|cloud|geometry)' "$UI_LOG" | tail -5
    ui_fail "the Docked Start page scrolls though its right column can be fitted ($last)"
  fi
  echo "ok   the Docked Start page does not scroll"
fi
ui_finish 'UI Start page: a project made from a git remote by its folder'"'"'s name, and the Docked page without a scroll bar'
