#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ProfileFillLook.cpp app/view/ProfileFillLook.hpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/profile-fill.mitcad-ui tools/ui-scripts/profile-fill.json
# Preferences › Sketch › Profile fill (mitcad#4496, GitHub
# mitcad/Mitcad#1507) through the real UI, the input script
# tools/ui-scripts/profile-fill.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/profile-fill.json), in the Floating and the Docked
# layout: by default a finished sketch's region is filled as before; a dark
# color at 10 % refills it at once, its hole stays unfilled and the hover's
# fill is no more opaque than the region's; at 0 % only the outlines show
# and the region is still hovered and picked; in sketch mode the edited
# sketch's regions follow a change at once; Restore Defaults brings the
# default fill back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-profile-fill-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-profile-fill.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/profile-fill.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
ui_start_display

# profile_fill NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own. The script ends with
# Restore Defaults, as the next layout starts.
profile_fill() {
  local name=$1
  shift
  echo "=== Profile fill, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/profile-fill.json" --save "$files/profile-fill.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/profile-fill.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the profile fill driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preferences: profile fill color #202020, opacity 10 %' "$name: a dark color at 10 % saved"
  ui_expect_log 'View profile fill: color #202020, opacity 10 %; drawn: 1 of 1 filled regions, 1 unfilled; hover fill opacity 10 %' \
    "$name: the finished sketch's region faint, its hole unfilled, the hover no stronger"
  ui_expect_log 'View profile fill: color #202020, opacity 0 %; drawn: 1 of 1 filled regions, 1 unfilled; hover fill opacity 0 %' \
    "$name: 0 %, the outlines only"
  ui_expect_log 'Selected: 1 profile' "$name: at 0 % the region still picked"
  ui_expect_log 'View profile fill: color #202020, opacity 30 %; drawn: 1 of 1 filled regions, 1 unfilled; hover fill opacity 30 %' \
    "$name: the edited sketch's regions follow at once"
  ui_expect_log 'Preferences: restore defaults, current group: sketch' "$name: Restore Defaults on the Sketch page"
  ui_expect_log 'TestDriver: done' "$name: Profile fill"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  profile_fill "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  profile_fill "Docked" --chrome=docked
fi
ui_finish 'UI profile fill'
