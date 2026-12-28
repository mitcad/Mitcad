#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserController.cpp
# check-all sources: app/browser/BrowserPreferences.cpp app/browser/BrowserPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/browser-sketch-buttons.mitcad-ui tools/ui-scripts/browser-sketch-buttons.json
# Sketch buttons on the Browser's feature rows (mitcad#3199) through the
# real UI, the shared input script
# tools/ui-scripts/browser-sketch-buttons.mitcad-ui (also run by
# tools/ui-windows-browser-sketch-buttons-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/browser-sketch-buttons.json): off by
# default; turned on in Preferences (with Show used sketches under their
# features) a button for each sketch on the folded feature rows, none on a
# feature without sketches, the list's button on a row too narrow for a
# button each; a double-click on a button opens its sketch, a single click
# does not; a right click gives the sketch row's menu; the list's button and
# Alt+Down give the list, whose choice opens the sketch or shows its menu;
# with a single click chosen in Preferences, a click opens it; with the eyes
# on (mitcad#7398), a click on the eye after a button shows or hides its
# sketch, the row folded; off again, no buttons.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-sketch-buttons-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-browser-sketch-buttons.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-sketch-buttons.mitcad-ui
"$cli" run "$here/ui-scripts/browser-sketch-buttons.json" --save "$work/buttons.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/buttons.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'browser sketch buttons driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Browser sketch buttons on, open with a double-click' 'the buttons turned on in Preferences, applied at once'
ui_expect_log 'Browser sketch buttons Root/Features/Extrude1: Sketch1' 'a button on a feature with one sketch'
ui_expect_log 'Browser sketch buttons Root/Features/Extrude2: Sketch1' 'and on the other feature of the shared sketch'
# Anchored: the driver's own echo of the script's expect-no-log line holds
# the same text.
grep -q '^Browser sketch buttons Root/Features/Fillet1' "$UI_LOG" && ui_fail 'Fillet1, which uses no sketch, has a button'
echo 'ok   no button on a feature without sketches'
ui_expect_log 'Browser sketch button open Root/Features/Extrude2/Sketch1' 'a double-click on a button opens its sketch'
ui_expect_log 'Browser sketch button menu Root/Features/Sweep1/Sketch2' "a right click gives the sketch row's menu"
ui_expect_log 'Editing sketch F5 (Sketch3)' "the list's choice opens its sketch"
ui_expect_log 'Browser sketch list Root/Features/Sweep1: ' 'Alt+Down shows the list'
ui_expect_log 'Browser sketch buttons on, open with a single click' 'a single click chosen in Preferences'
ui_expect_log 'Browser sketch button open Root/Features/Extrude1/Sketch1' 'a single click opens the sketch'
ui_expect_log 'Browser sketch eye click Root/Features/Extrude1/Sketch1' "a click on a button's eye shows and hides the sketch"
ui_expect_log 'Browser sketch buttons off, open with a single click' 'turned off again'
ui_expect_log 'TestDriver: done' 'the feature rows open their sketches from their buttons'
ui_finish 'UI browser sketch buttons'
