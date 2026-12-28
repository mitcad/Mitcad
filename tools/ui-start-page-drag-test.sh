#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCardDrag.hpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp core/vcs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-drag.mitcad-ui
# A project design's card dragged onto a folder on the Start page
# (mitcad#7379, cloud report #2580) through the real UI, the shared input
# script tools/ui-scripts/start-page-drag.mitcad-ui (also run by
# tools/ui-windows-start-page-drag-test.ps1 and
# tools/ui-macos-start-page-drag-test.sh), in the Floating and the Docked
# layout: list rows onto the folder tree, cards onto a folder button and
# the breadcrumb, a name that is there already, a drag that a dialog ends.
# Checked after each with the system's git: one version for each move and
# for the save between them, none for the drops that move nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-drag-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

# The project in the test's own data folder, which ui_cleanup removes.
work=$UI_DATA/start-page-drag
export MITCAD_TEST_WORK=$work
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$shop/parts/sub"
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
project_cli run "$here/ui-scripts/start-page.json" --save "$shop/plate.mitcad"
for design in bracket parts/bracket parts/sub/pin; do
  cp "$shop/plate.mitcad" "$shop/$design.mitcad" || ui_fail "the design $design"
done
# A project of the designs that are there: its first version has them.
project_cli project create "$shop" --author "Ada Tester <ada@example.invalid>"
echo "ok   the project is made"

export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-drag.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  before=$(git -C "$shop" rev-list --count main)
  ui_start_app --ui=qt --no-mcp --chrome="$chrome"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: the steps"
  added=$(($(git -C "$shop" rev-list --count main) - before))
  moves=$(git -C "$shop" log "-$added" --format=%s main | grep -c '^Move ')
  [ "$added" -eq 5 ] && [ "$moves" -eq 4 ] ||
    ui_fail "$chrome: $added new versions, $moves of them moves; expected four moves and a save"
  # The save, after the first move and before the three others.
  git -C "$shop" diff-tree --no-commit-id --name-only -r main~3 > "$work/saved.txt"
  grep -qx 'parts/sub/plate.mitcad' "$work/saved.txt" ||
    ui_fail "$chrome: the save's version has $(tr '\n' ' ' < "$work/saved.txt")"
  [ -z "$(git -C "$shop" status --porcelain)" ] || ui_fail "$chrome: a file of a move is in no version"
  designs=$(git -C "$shop" ls-files '*.mitcad' | LC_ALL=C sort | tr '\n' ' ')
  [ "$designs" = 'bracket.mitcad parts/bracket.mitcad parts/sub/pin.mitcad plate.mitcad ' ] ||
    ui_fail "$chrome: the designs are $designs"
  echo "ok   $chrome: a version for each move, the save at the new path, every design back where it was"
done
ui_finish 'UI Start page: a design dragged onto a folder of its project'
