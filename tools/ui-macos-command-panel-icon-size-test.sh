#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/UiSizes.cpp app/framework/UiSizes.hpp app/framework/PanelIcons.hpp
# check-all sources: app/framework/IconSizeStyle.cpp app/framework/CommandPanel.cpp app/framework/TestDriverChrome.cpp
# check-all sources: tools/cli tools/ui-scripts/command-panel-icon-size.mitcad-ui
# check-all sources: tools/ui-scripts/command-panel-icon-size.json
# The command panel's icons at a size of their own (mitcad#7665) on macOS:
# the shared steps tools/ui-scripts/command-panel-icon-size.mitcad-ui of
# tools/ui-command-panel-icon-size-test.sh in the Qt frontend, Floating and
# Docked, each at 100 % with the panel's icons at 150 % in a wide panel on the
# light theme, and at Text size 120 %, Icon size 105 % and the panel's icons
# at 200 % in the least width on the dark one. (The Settings window has no OK
# and no question: its steps are tools/ui-macos-startup-restart-test.sh's.)
# Usage: tools/ui-macos-command-panel-icon-size-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-command-panel-icon-size}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files" "$MITCAD_SETTINGS_DIR/mitcad.org"
design=$UI_OUT/files/joint.mitcad
"$2" run "$here/ui-scripts/command-panel-icon-size.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

# run <layout> <theme> <text%> <icon%> <panel%> <width>
run() {
  local name="$1, text $3%, icons $4%, the panel's icons $5%"
  {
    printf '[appearance]\ntheme=%s\ntextSize=%s\niconSize=%s\ncommandPanelIconSize=%s\n\n' "$2" "$3" "$4" "$5"
    printf '[floating]\ncommandCardWidth=%s\n\n[commandPanel]\ndockWidth=%s\n\n' "$6" "$6"
    printf '[view]\nanimate=false\n'
  } > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
  MITCAD_TEST_TEXT_SIZE=$3 MITCAD_TEST_ICON_SIZE=$4 MITCAD_TEST_PANEL_ICONS=$5 MITCAD_TEST_FONT=system \
    MITCAD_TEST_INPUT=$here/ui-scripts/command-panel-icon-size.mitcad-ui \
    ui_run_app "command-panel-icon-size-$1-$5" --ui=qt --no-recovery --no-mcp "--chrome=$1" --open "$design"
  ui_expect_log "^Command panel icons: $5%, symbol $((24 * $5 / 100)), [0-9]+ choices, icons $((20 * $5 / 100))\$" \
    "$name: the panel's icons at their size"
  ui_expect_log '^TestDriver: done' "$name: every Joint Type, Play and Extent 2 whole and clicked"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed driver assertion"
}

for layout in floating docked; do
  run "$layout" light 100 100 150 520
  run "$layout" dark 120 105 200 0
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt command panel icon size'
