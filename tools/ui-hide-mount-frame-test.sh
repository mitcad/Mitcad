#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp
# check-all sources: app/MainWindowContextMenu.cpp app/MainWindowVisibility.cpp tools/cli
# check-all sources: tools/ui-scripts/hide-mount-frame.mitcad-ui tools/ui-scripts/hide-mount-frame.json
# Hiding a mount frame from the view (mitcad#7679) through the real UI, the
# shared input script tools/ui-scripts/hide-mount-frame.mitcad-ui (also run
# by tools/ui-windows-hide-mount-frame-test.ps1 and
# tools/ui-macos-hide-mount-frame-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/hide-mount-frame.json): a component with two mount
# frames. A frame clicked in the view is hidden by V and by Hide > Hide
# Joint Origin of its context menu, both frames by Hide > Hide Origins of
# Part and, both selected, by Hide > Hide 2 Joint Origins (mitcad#7808),
# each in one undo step that Undo takes back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hide-mount-frame-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hide-mount-frame.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/hide-mount-frame.mitcad-ui
"$cli" run "$here/ui-scripts/hide-mount-frame.json" --save "$work/frames.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/frames.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the mount frame driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Hid joint origin ' 'Hide Joint Origin hides the frame clicked'
ui_expect_log 'Undo: Hide Origins of Part' 'Hide Origins of Part is one undo step'
ui_expect_log 'TestDriver: done' 'mount frames hidden from the view'
ui_finish 'UI hide mount frame'
