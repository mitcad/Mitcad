#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/MainWindowTimelinePanel.cpp app/browser/BrowserPreferences.cpp
# check-all sources: app/browser/TimelineWindow.cpp app/framework/GlassCard.cpp app/view/ViewController.cpp
# check-all sources: tools/ui-scripts/timeline-drag-out.mitcad-ui
# Preferences › Browser and Timeline › Drag the Timeline out by its edge
# (mitcad#6989) through the real UI in the Floating layout, one start of
# MitCad with a fresh profile running
# tools/ui-scripts/timeline-drag-out.mitcad-ui: on (the default), a drag on
# the strip's edge puts the Timeline in a window of its own; cleared in a
# second design's window, the same drag in the first's leaves the strip at
# the bottom, while View › Panels › Timeline in Separate Window works; the
# setting outlives Restore Default Layout; on again, the drag works again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-drag-out-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/timeline-drag-out.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'timeline drag-out driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Timeline dragged out of the window' 'on, the strip is dragged out by its edge'
ui_expect_log 'Preferences: timeline drag-out off' 'Preferences turned the drag-out off'
ui_expect_log 'Timeline drag-out off: the strip stays' 'off, the strip stays at the bottom'
ui_expect_log 'Preferences: timeline drag-out on' 'Preferences turned the drag-out on again'
ui_expect_log 'TestDriver: done' 'every window follows, the entry works, Restore Default Layout leaves the setting'
ui_finish 'UI timeline drag-out preference'
