#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/framework/TitleBar.cpp app/framework/TestDriverDocuments.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: tools/cli tools/ui-scripts/document-tab-width.mitcad-ui tools/ui-scripts/document-tab-names.json
# A short name's tab in the top bar keeps the width of its name
# (mitcad#5570): a design with a nine-letter name (Baseplate) opened as
# the first design in the window, in the Floating and in the Docked layout,
# on the light colour scheme of Qt's GTK platform theme (the look review's
# run that showed "Ba…te"). Its tab is as wide as it asks for and shows the
# name whole right after it opened, after a switch of the theme and after a
# change of the application font
# (tools/ui-scripts/document-tab-width.mitcad-ui). The pictures
# (document-tab-width-<layout>-opened.png and -font.png) are kept in the
# test's folder (MITCAD_UI_LOG_DIR when check-all gives one).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-document-tab-width-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-document-tab-width.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/document-tab-names.json" --save "$work/Baseplate.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
export MITCAD_TEST_COLOR_SCHEME=light
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/document-tab-width.mitcad-ui
pictures=${MITCAD_UI_LOG_DIR:-$root/build}
ui_start_display
for layout in floating docked; do
  echo "--- $layout"
  export TAB_WIDTH_LAYOUT=$layout
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome="$layout" --open "$work/Baseplate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "document tab width driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: document tab 0 whole: ' "the tab shows Baseplate whole ($layout)"
  ui_expect_log 'TestDriver: done' "the short name's tab is as wide as its name after opening, a theme and a font change ($layout)"
  for shot in opened font; do
    [ -s "$work/document-tab-width-$layout-$shot.png" ] &&
      cp "$work/document-tab-width-$layout-$shot.png" "$pictures/document-tab-width-$layout-$shot.png"
  done
done
ui_finish 'UI document tab width'
