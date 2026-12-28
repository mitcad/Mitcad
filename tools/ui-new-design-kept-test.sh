#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/WindowManager.cpp app/WindowManager.hpp app/MainWindow.cpp app/MainWindowStart.cpp
# check-all sources: app/DocumentFrame.cpp app/files/MainWindowFiles.cpp app/files/MainWindowOpenSave.cpp
# check-all sources: app/framework/QuickAccessGroup.cpp app/framework/TestDriverDocuments.cpp
# check-all sources: tools/ui-scripts/new-design-kept.mitcad-ui tools/ui-scripts/start-page.json tools/cli
# A design made with New Design stays open when another design is opened
# (mitcad#6295, GitHub mitcad/Mitcad#1892), by the shared driver script
# tools/ui-scripts/new-design-kept.mitcad-ui (also run by
# tools/ui-windows-new-design-kept-test.ps1): from the Start page at launch
# New Design, then File › Open Recent, Open…, a second New Design, the
# default units changed, and Open in the current window; Floating, then
# Docked (each layout has its own document tabs and menu bar), each with a
# new user's settings.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-new-design-kept-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-new-design-kept.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
for name in a b c d; do
  "$cli" run "$here/ui-scripts/start-page.json" --save "$work/open-$name.mitcad" || exit 1
done
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/new-design-kept.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  # A new user's settings: none that the run before left.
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
  ui_expect_log 'TestDriver: done' "$chrome: the steps"
  ui_expect_log "Document tabs shown: 'Untitled' 'open-a'" "$chrome: the new design's tab beside the recent design's"
done
ui_finish 'UI New Design kept when another design is opened'
