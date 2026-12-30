#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PreferenceLinks.cpp app/framework/PreferenceLinks.hpp
# check-all sources: app/framework/KeyboardStop.cpp app/framework/KeyboardStop.hpp
# check-all sources: app/framework/PreferencesSearch.cpp app/framework/PreferencesSearch.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ListLineLayout.cpp app/sketch/SketchPalette.cpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/preference-links.mitcad-ui tools/ui-scripts/sketch-profiles-on-open.json
# check-all sources: app/MainWindowPanelHelp.cpp app/framework/CommandPanelHeader.cpp
# check-all sources: app/commands/ExtrudeCommands.cpp app/MainWindow.cpp app/MainWindowSelectionStep.cpp
# check-all sources: app/view/PreferencePages.cpp app/OcctViewerCubePlace.cpp
# Preference links (mitcad#3246, GitHub mitcad/Mitcad#857) through the real
# UI, the shared input script tools/ui-scripts/preference-links.mitcad-ui
# on the design of tools/ui-scripts/sketch-profiles-on-open.json, in a window
# 1024 wide: the Sketch Palette's Show profiles button opens Preferences on
# Sketch at Show profiles when a sketch opens, by a click and by Return, and
# the sketch stays open with Show profiles as it was left; a card's settings
# button (mitcad#5827): Extrude's card has one in its title row between Edit
# Parameters and Help, none after its fields, Distance on its label's row with
# Flip after it; the button opens Extrude at Extrude starts with, new and
# edited, and the typed distance stays, the keyboard in Distance after a
# click; Tab reaches the button after the card's last field, it shows its
# focus ring, and Space and Return open the same setting (mitcad#6317);
# Chamfer's opens Design at Default distance; the Selection card's settings
# button (mitcad#6009), at the right end of its heading row, opens the
# Selection card page, by a click that leaves the keyboard where it was and,
# reached by Tab from the orientation cube's stops, by Space and Return, with
# its focus ring and the selection kept (mitcad#6453). In English with
# the Floating layout and the light theme, and in this test's twin in Polish
# with the Docked layout and the dark theme (the steps name controls, not texts).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preference-links-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-preference-links.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/preference-links.mitcad-ui
# Esc is the dialog's Cancel: nothing in Preferences changes.
export MITCAD_TEST_PREFERENCES_DONE=Escape
"$cli" run "$here/ui-scripts/sketch-profiles-on-open.json" --save "$work/links.mitcad" || exit 1

# run name title [arguments...]: one start of MitCad on the design with the
# shared steps; the app ends with them.
run() {
  local name=$1
  export MITCAD_TEST_PREFERENCES_TITLE=$2
  shift 2
  echo "--- $name"
  ui_start_app --ui=qt --no-mcp --open "$work/links.mitcad" "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the preference links driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the preference links driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preference page sketch opened' \
    "$name: the palette's settings button opens Preferences on Sketch"
  ui_expect_log 'Preference link extrude_settings opened: extrude at preferencesExtrudeStart' \
    "$name: Extrude's settings button opens Extrude starts with"
  ui_expect_log 'Preference link distance_settings opened: design at preferencesDefaultDistance' \
    "$name: Chamfer's settings button opens Default distance"
  ui_expect_log 'TestDriver: focus ring: commandHeader_settings: ' \
    "$name: Tab reaches the settings button, which shows its focus ring"
  # (Its place on the heading's row: the script's wait-log of "Selection
  # card title row: …, settings".)
  ui_expect_log 'Selection card settings at ' "$name: the Selection card shows its settings button"
  ui_expect_log 'Preference link selection_card_settings opened: selection_card at selectionCardFields' \
    "$name: the Selection card's settings button opens the Selection card page"
  ui_expect_log 'TestDriver: focus ring: selectionCardSettings: ' \
    "$name: Tab reaches the Selection card's settings button, which shows its focus ring"
  ui_expect_log 'TestDriver: done' "$name: the sketch and the command kept their values, an edit has the button too"
}

ui_start_display
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run 'English, Floating' '^Preferences$' --chrome=floating
fi
if ui_layout_part docked; then
  # MitCad's own dark palette on Qt's generic platform theme, as
  # tools/ui-theme-preference-test.sh starts it.
  export QT_QPA_PLATFORMTHEME=generic
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  printf '[appearance]\ntheme=dark\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  run 'Polish, Docked, dark' '^Preferencje$' --chrome=docked --language pl
  ui_expect_log 'Theme: dark (preference' 'Polish, Docked, dark: the dark theme'
fi
ui_finish 'UI preference links'
