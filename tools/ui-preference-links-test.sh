#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PreferenceLinks.cpp app/framework/PreferenceLinks.hpp
# check-all sources: app/framework/PreferencesSearch.cpp app/framework/PreferencesSearch.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ListLineLayout.cpp app/sketch/SketchPalette.cpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/preference-links.mitcad-ui tools/ui-scripts/sketch-profiles-on-open.json
# A field's preference link (mitcad#3246, GitHub mitcad/Mitcad#857) through
# the real UI, the shared input script tools/ui-scripts/preference-links.mitcad-ui
# (also run by tools/ui-windows-preference-links-test.ps1 and
# tools/ui-macos-preference-links-test.sh) on the design of
# tools/ui-scripts/sketch-profiles-on-open.json, in a window 1024 wide: the
# Sketch Palette's Show profiles button opens Preferences on Sketch at Show
# profiles when a sketch opens, by a click and by Return, and the sketch
# stays open with Show profiles as it was left; a new Extrude's Operation
# button opens General at Extrude starts with, its Distance button (Tab,
# Return) Default distance, and the typed distance stays; an edit has no
# button. Twice: in English with the Floating layout, and in Polish with the
# Docked layout (the steps name controls, not texts).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preference-links-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-preference-links.XXXXXX")
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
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
  ui_expect_log 'Preference link show_profiles_on_open opened: sketch at showProfilesOnOpen' \
    "$name: Show profiles' button opens Show profiles when a sketch opens"
  ui_expect_log 'Preferences setting shown: showProfilesOnOpen on ' "$name: Preferences shows it on its page"
  ui_expect_log 'Preference link extrude_start opened: general at preferencesExtrudeStart' \
    "$name: Extrude's Operation button opens Extrude starts with"
  ui_expect_log 'Preference link default_distance opened: general at preferencesDefaultDistance' \
    "$name: Extrude's Distance button opens Default distance from the keyboard"
  ui_expect_log 'TestDriver: done' "$name: the sketch and the command kept their values, an edit has no button"
}

ui_start_display
run 'English, Floating' '^Preferences$' --chrome=floating
run 'Polish, Docked' '^Preferencje$' --chrome=docked --language pl
ui_finish 'UI preference links'
