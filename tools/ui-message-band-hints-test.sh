#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MessageBandHints.cpp app/framework/MessageLog.cpp app/framework/MessageBand.cpp
# check-all sources: app/framework/MessageBandTime.cpp
# check-all sources: app/MainWindow.cpp app/view/ViewController.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/message-band-hints.mitcad-ui tools/ui-scripts/sketch-drag-join.json
# Preferences › Appearance › Show hints in the message band (mitcad#4535,
# GitHub mitcad/Mitcad#1486) through the real UI in the Floating layout, on
# a design that mitcad-cli makes (tools/ui-scripts/sketch-drag-join.json):
# with the default (on) a sketch point's drag shows its hint in full in the
# message band; unchecked in Preferences and OK, the setting is saved, the
# same drag's hint is kept out of the band and View › Message History lists
# it. Then Keep messages in the band (mitcad#6253): 15 s and Until closed
# saved and taken by the window's band, a message held while the pointer is
# over it, and one closed by its close button. The steps are tools/ui-scripts/message-band-hints.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-message-band-hints-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-message-band-hints.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/message-band-hints.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-drag-join.json" --save "$work/hints.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/hints.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'message band hints driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Message band full: hint Drag: ' 'on (the default), the drag hint shows in full'
ui_expect_log 'Preferences: message band hints hidden' 'Preferences turned the hints off'
ui_expect_log 'Message band kept out: hint Drag: ' 'off, the drag hint is kept out of the band'
ui_expect_log 'Message band time: 15000 ms' 'Preferences set the band to 15 s'
ui_expect_log 'Message band held under the pointer: info A message to read' 'the pointer over a message holds it'
ui_expect_log 'Message band time: until closed' 'Preferences set the band to Until closed'
ui_expect_log 'TestDriver: done' 'View > Message History lists the drag hint kept out of the band'
ui_finish 'UI message band hints preference'
