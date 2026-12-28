#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCardDrag.hpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp core/vcs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-drag.mitcad-ui
# A project design's card dragged onto a folder on the Start page
# (mitcad#7379) on macOS, through the shared script of
# tools/ui-start-page-drag-test.sh (Linux) and
# tools/ui-windows-start-page-drag-test.ps1 (Windows), in the Floating and
# the Docked layout, on one Local project, Shop.
# Usage: tools/ui-macos-start-page-drag-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
command -v git > /dev/null || { echo "FAIL: git is required" >&2; exit 2; }
UI_TIMEOUT=240
# The script looks for the project under ${MITCAD_TEST_WORK}/projects:
# ui_init's MITCAD_PROJECTS_DIR.
export MITCAD_TEST_WORK=$UI_ROOT
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$shop/parts/sub"
setup() {
  "$cli" "$@" >> "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; echo "FAIL: mitcad-cli $*"; exit 1; }
}
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
setup run "$here/ui-scripts/start-page.json" --save "$shop/plate.mitcad"
for design in bracket parts/bracket parts/sub/pin; do
  cp "$shop/plate.mitcad" "$shop/$design.mitcad" || { echo "FAIL: the design $design"; exit 1; }
done
setup project create "$shop" --author "Ada Tester <ada@example.invalid>"
ui_pass "the project is made"

for chrome in floating docked; do
  MITCAD_START_PAGE=1 MITCAD_TEST_INPUT=$here/ui-scripts/start-page-drag.mitcad-ui \
    ui_run_app "start-page-drag-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome"
  ui_expect_log '^TestDriver: done' "$chrome: the steps"
  if grep -Eq '^TestDriver: FAIL' "$UI_LOG_FILE"; then
    ui_fail "$chrome: a failed driver assertion"
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: the Start page: a design dragged onto a folder of its project"
