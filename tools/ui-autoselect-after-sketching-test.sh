#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/framework/AutoselectPanel.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp
# check-all sources: app/commands/ProfilePicks.cpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/autoselect-after-sketching.mitcad-ui
# check-all sources: tools/ui-scripts/autoselect-after-sketching.json
# Show Autoselect after sketching (mitcad#3797) through the real UI, the
# input script tools/ui-scripts/autoselect-after-sketching.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/autoselect-after-sketching.json),
# in the Floating and the Docked layout: on (the default), a finished sketch's
# Autoselect groups are offered and nothing is selected; turned off in
# Preferences › Sketch, Autoselect goes at once and a finished sketch does not
# bring it back; Extrude still starts as before, Manual Profile Selection turned
# on leaves the areas for clicks and is remembered by the next new Extrude;
# a profile clicked with no command is selected, and turned on again,
# Autoselect is offered at once with that selection kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-autoselect-after-sketching-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-autoselect-after-sketching.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/autoselect-after-sketching.mitcad-ui
# Panels remember their values, as for a user (ui-test-lib.sh turns that
# off): the next new Extrude starts with Manual Profile Selection as the
# OK before left it. The script sets that check off as it starts.
export MITCAD_REMEMBER_PANEL_VALUES=1
# A window high enough that Extrude's panel does not scroll (mitcad#3642).
UI_SCREEN_HEIGHT=1100
ui_start_display

# autoselect NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own. The script ends with the
# preference on again, as it starts.
autoselect() {
  local name=$1
  shift
  echo "=== Show Autoselect after sketching, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/autoselect-after-sketching.json" --save "$files/sketches.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/sketches.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Autoselect driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Autoselect offered: drawn 1, all 1' "$name: on, a finished sketch's groups offered"
  ui_expect_log 'Show Autoselect after sketching off: Autoselect hidden' "$name: off, Autoselect gone at once"
  ui_expect_log 'Extrude Manual Profile Selection on: Profiles hold 0 of F2' \
    "$name: Manual Profile Selection leaves the areas for clicks"
  ui_expect_log 'Panel Extrude manual_profiles: remembered on' "$name: the next new Extrude remembers it"
  ui_expect_log 'Show Autoselect after sketching on: Autoselect shown' "$name: on again, offered at once"
  ui_expect_log 'TestDriver: done' "$name: Autoselect follows the preference, Extrude's picks as before"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  autoselect "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  autoselect "Docked" --chrome=docked
fi
ui_finish 'UI Show Autoselect after sketching'
