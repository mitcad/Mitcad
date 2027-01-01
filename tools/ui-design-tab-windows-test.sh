#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DesignWindows.cpp app/framework/DesignWindows.hpp app/ViewerVisibility.cpp
# check-all sources: app/DocumentFrame.cpp app/WindowManager.cpp app/WindowManager.hpp app/MainWindowParameterEdits.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/ParametersDialog.cpp app/print/MaterialsDialog.cpp
# check-all sources: app/browser/EditSight.cpp app/browser/EditSight.hpp app/browser/TablesPage.cpp
# check-all sources: app/framework/TestDriverDocuments.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: app/framework/TestDriver.cpp app/framework/WindowStyle.cpp app/framework/DesignTags.cpp
# check-all sources: app/MainWindowPanelLayouts.cpp app/framework/TestDriver.cpp app/framework/WindowStyle.cpp
# check-all sources: tools/ui-scripts/design-tab-windows.mitcad-ui tools/ui-scripts/parameters-window-place.json
# check-all sources: tools/ui-scripts/parameter-tabs.json app/browser/TablesPage.hpp
# A design's modeless windows go and come with its tab, and an open
# Parameters window shows the design in sight (mitcad#6691, GitHub
# mitcad/Mitcad#1932), by the shared driver script
# tools/ui-scripts/design-tab-windows.mitcad-ui: New Design with Materials
# and Parameters open, a saved design opened, the tabs chosen back and
# forth, a second New Design; Floating, then Docked (each layout has its
# own document tabs, and only Docked has docks that go with a tab), each
# with a new user's settings.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-tab-windows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-design-tab-windows.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/parameters-window-place.json" --save "$work/bracket.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
# A design with a table, closed in the script.
"$cli" run "$here/ui-scripts/parameter-tabs.json" --save "$work/screws.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design with a table"; exit 1; }
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/design-tab-windows.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  # A new user's settings: no kept place that the run before left.
  mkdir -p "$UI_CONFIG/Mitcad"
  : > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$chrome: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: the windows go with the tab of their design"
done
ui_finish 'UI windows of a design go with its tab'
