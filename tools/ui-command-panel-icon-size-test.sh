#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/UiSizes.cpp app/framework/UiSizes.hpp app/framework/PanelIcons.hpp
# check-all sources: app/framework/IconSizeStyle.cpp app/framework/CommandPanel.cpp app/framework/StartupPreferences.cpp
# check-all sources: app/framework/TestDriverChrome.cpp app/view/ViewController.cpp app/view/PreferencePages.cpp
# check-all sources: tools/ui-scripts/command-panel-icon-size.mitcad-ui tools/ui-scripts/command-panel-icon-size.json
# check-all sources: tools/ui-scripts/command-panel-icon-size-change.mitcad-ui
# check-all sources: tools/ui-scripts/command-panel-icon-size-reset.mitcad-ui tools/cli
# Preferences › Appearance › Command panel icon size (mitcad#7665) through
# the real UI, in the Floating and the Docked layout, two starts each:
#   1. Text size and Icon size 100 %, the panel's icons 150 %, in a panel
#      dragged wide, on the light theme: the icon choices of Joint and
#      Extrude 30 px while the toolbar's icons stay as they were, every Joint
#      Type, Play and Extrude's Extent 2 clicked. Then Icon size one step up
#      in Preferences leaves the panel's size; the panel's icons 200 %, Text
#      size 120 % and the Dark theme chosen for the next start.
#   2. Started again on those settings, in the panel's least width: the same
#      steps at the largest icons. Then Same as Icon size takes the setting
#      back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-command-panel-icon-size-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-command-panel-icon-size.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The sizes alone, and MitCad's own dark palette on Qt's generic platform
# theme (as tools/ui-theme-preference-test.sh).
unset QT_SCALE_FACTOR MITCAD_USER_QT_SCALE_FACTOR GTK_THEME MITCAD_TEST_COLOR_SCHEME
export QT_QPA_PLATFORMTHEME=generic
# As tools/ui-joint-face-offsets-test.sh: the test reads logged places and
# widgets, never the view's pixels, and waits for what each step shows.
export MITCAD_VIEWPORT_AA=off MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_TEST_FONT=system
conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
ui_start_display

# run <layout> <steps after the common ones> <text%> <icon%> <panel%>
run() {
  local name="$1, text $3%, icons $4%, the panel's icons $5%" command last
  echo "--- $name"
  export MITCAD_TEST_TEXT_SIZE=$3 MITCAD_TEST_ICON_SIZE=$4 MITCAD_TEST_PANEL_ICONS=$5
  cat "$here/ui-scripts/command-panel-icon-size.mitcad-ui" "$here/ui-scripts/$2" > "$work/steps.mitcad-ui"
  export MITCAD_TEST_INPUT=$work/steps.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/joint.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Command panel icons: $5%, symbol $((24 * $5 / 100)), " "$name: the command's symbol"
  ui_expect_log " choices, icons $((20 * $5 / 100))" "$name: the 20 px choices at $((20 * $5 / 100)) px"
  ui_expect_log 'TestDriver: done' "$name: every Joint Type, Play and Extent 2 whole and clicked"
  # Nothing of the panels cut as they were laid out last.
  for command in Joint Extrude; do
    last=$(grep -E "^Panel $command inputs(: none clipped| clipped: )" "$UI_LOG" | tail -1)
    [ "$last" = "Panel $command inputs: none clipped" ] || ui_fail "$name: $command: ${last:-no inputs logged}"
  done
}

# panel_width <layout> <at least> <at most>: Joint's panel as it was laid out last.
panel_width() {
  local width
  width=$(sed -n 's/^Panel Joint width \([0-9]*\) of [0-9]*$/\1/p' "$UI_LOG" | tail -1)
  if [ -n "$width" ] && [ "$width" -ge "$2" ] && [ "$width" -le "$3" ]; then
    echo "ok   $1: Joint's panel $width px wide"
  else
    ui_fail "$1: Joint's panel is ${width:-?} px wide, not $2 to $3"
  fi
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  "$cli" run "$here/ui-scripts/command-panel-icon-size.json" --save "$work/joint.mitcad" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }
  mkdir -p "$(dirname "$conf")"
  printf '[appearance]\ntheme=light\ntextSize=100\niconSize=100\ncommandPanelIconSize=150\n\n' > "$conf"
  printf '[floating]\ncommandCardWidth=520\n\n[commandPanel]\ndockWidth=520\n\n[view]\nanimate=false\n' >> "$conf"
  run "$layout" command-panel-icon-size-change.mitcad-ui 100 100 150
  panel_width "$layout" 440 540
  grep -q '^commandPanelIconSize=200$' "$conf" || ui_fail "$layout: the panel's 200% is not saved"
  # Without the docks' kept arrangement (mitcad#2070), which would give the
  # Docked panel its width at quit instead of the least one.
  sed -i '/^\[dockState\]/,/^\[/{/^\[dockState\]/d;/^\[/!d}' "$conf"
  run "$layout" command-panel-icon-size-reset.mitcad-ui 120 105 200
  panel_width "$layout" 280 400
  grep -q '^commandPanelIconSize=' "$conf" && ui_fail "$layout: Same as Icon size left the setting"
  grep -q '^iconSize=105$' "$conf" || ui_fail "$layout: Icon size 105% is not kept"
  echo "ok   $layout: Same as Icon size takes the setting back"
done
ui_finish 'UI command panel icon size'
