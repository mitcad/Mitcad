#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/ChoiceDropDowns.cpp app/framework/Command.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/PreferenceLinks.cpp app/MainWindowPanelHelp.cpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencePages.cpp tools/cli
# check-all sources: tools/ui-scripts/joint-drop-downs.mitcad-ui tools/ui-scripts/joint-drop-downs.json
# Joint's Type, Slide Along and Animate as drop-down lists of their names
# (mitcad#7660, GitHub mitcad/Mitcad#2063) through the real UI, the input
# script tools/ui-scripts/joint-drop-downs.mitcad-ui: switched on and off in
# Preferences from the open Joint card's settings button, the card's rows
# follow at once with their values and the keyboard kept. In the dark theme
# at Text size and Icon size 200 % and the narrow panel, in the Floating and
# the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-drop-downs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Left after a run by hand, with its pictures; a check keeps those in its
# log folder.
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-drop-downs.XXXXXX") || exit 2
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-drop-downs.mitcad-ui
"$cli" run "$here/ui-scripts/joint-drop-downs.json" --save "$work/joint.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display
# MitCad's own dark palette on Qt's generic platform theme and the larger
# sizes, as tools/ui-extrude-drop-downs-test.sh starts them.
unset QT_SCALE_FACTOR MITCAD_USER_QT_SCALE_FACTOR GTK_THEME MITCAD_TEST_COLOR_SCHEME
export QT_QPA_PLATFORMTHEME=generic
conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- The $layout layout"
  export MITCAD_TEST_LAYOUT=$layout
  mkdir -p "$(dirname "$conf")"
  printf '[appearance]\ntheme=dark\ntextSize=200\niconSize=200\n' > "$conf"
  ui_start_app --ui=qt --no-mcp --open "$work/joint.mitcad" --chrome="$layout"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the joint drop-downs driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Panel Joint input kind: drop-down (preference)' "$layout: Type is a list while the card is open"
  ui_expect_log 'Panel Joint input kind: icon buttons (preference)' "$layout: and icon buttons again"
  ui_expect_log 'TestDriver: done' "$layout: the values and the keyboard kept"
done
ui_finish "UI Joint's options as drop-down lists by the card's settings button"
