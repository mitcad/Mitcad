#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-list-scroll.mitcad-ui tools/cli
# The Start page's designs scroll in a list of their own, not the whole page
# (mitcad#6967), through the real UI, the shared input script
# tools/ui-scripts/start-page-list-scroll.mitcad-ui (also run by
# tools/ui-windows-start-page-list-scroll-test.ps1), in the Floating and the
# Docked layout at 1280 x 800, on one Local project with 24 designs at its
# top and one in a folder: as cards and as list rows, with the wheel and
# with the keyboard down to the last design, the rest of the page in its
# place; the page scrolls only in a window lower than its least height.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-list-scroll-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

# The project in the test's own data folder, which ui_cleanup removes: one
# design made, the others its copies (the page lists the files in the
# project's folder, saved as versions or not).
work=$UI_DATA/list-scroll
mkdir -p "$work/projects"
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
project_cli project init "$shop" --author "Ada Tester <ada@example.invalid>"
mkdir -p "$shop/parts"
project_cli run "$here/ui-scripts/start-page.json" --save "$shop/parts/gear.mitcad"
for number in $(seq -w 1 24); do
  cp "$shop/parts/gear.mitcad" "$shop/part-$number.mitcad" || ui_fail "the design part-$number"
done
echo "ok   the project is made"

export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-list-scroll.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'Start page list scrolled to card Shop/part-24.mitcad: ' "$chrome: the keyboard reaches the last design"
  ui_expect_log 'TestDriver: done' "$chrome: only the designs' list scrolls"
done
ui_finish 'UI Start page: the designs scroll in a list of their own'
