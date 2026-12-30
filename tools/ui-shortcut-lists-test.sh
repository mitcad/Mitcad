#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/ShortcutGroups.cpp app/framework/MenuSort.cpp
# check-all sources: app/framework/SortHeader.cpp app/framework/CommandRegistry.cpp app/framework/CommandLayout.cpp app/MainWindow.cpp tools/cli
# check-all sources: tools/ui-scripts/shortcut-lists.mitcad-ui tools/ui-scripts/shortcut-conflicts.json
# Keyboard Shortcuts sorted by command, grouped as the toolbar and filtered
# by having a shortcut (mitcad#7315, GitHub mitcad/Mitcad#2001) through the
# real UI, the input script tools/ui-scripts/shortcut-lists.mitcad-ui on a
# design with a sketch that mitcad-cli makes: it opens at 3D View outside
# sketches and at Sketch in one; the Command header sorts A to Z, Z to A and
# not at all, by clicks and by keys; Group by toolbar's headings are the
# toolbar's; With and Without Shortcuts keep and hide Extrude; the choices
# are there at the next opening. The rows' exact order is the unit test's (app/tests/shortcut_dialog.cpp).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shortcut-lists-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-shortcut-lists.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-lists.mitcad-ui
"$cli" run "$here/ui-scripts/shortcut-conflicts.json" --save "$work/lists.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/lists.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the keyboard shortcuts lists driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Keyboard Shortcuts context filter: Sketch' 'it opens at Sketch in a sketch'
ui_expect_log 'Keyboard Shortcuts headings: Solid (Create, Modify, ' "the headings are the toolbar's"
ui_expect_log 'TestDriver: done' 'every step of the keyboard shortcuts lists passed'
ui_finish 'UI keyboard shortcuts lists'
