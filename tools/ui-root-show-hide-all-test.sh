#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/MainWindowVisibility.cpp tools/cli
# check-all sources: tools/ui-scripts/root-show-hide-all.mitcad-ui tools/ui-scripts/root-show-hide-all.json
# Hide All and Show All in the Browser's root menu (mitcad#3090, GitHub
# mitcad/Mitcad#1063) through the real UI, the shared input script
# tools/ui-scripts/root-show-hide-all.mitcad-ui (also run by
# app.ui-macos-root-show-hide-all) on a design that mitcad-cli makes
# (tools/ui-scripts/root-show-hide-all.json): a root body and three
# top-level components, one with a hidden body and a hidden nested
# component, one shown by Show When. Hide All hides the root body and the
# two components without a condition in one undo step; Show All brings
# them back with the nested items still hidden; sketches, construction and
# the origin are untouched; Undo takes each back in one step. Show All,
# Including Nested (mitcad#7392, GitHub mitcad/Mitcad#1999) on the root
# shows every level at once, on the nested component's row that component
# with its hidden parent and nothing else; both also four levels deep, with
# a component placed twice there (mitcad#8154, GitHub mitcad/Mitcad#2157).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-root-show-hide-all-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-root-show-hide-all.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/root-show-hide-all.mitcad-ui
"$cli" run "$here/ui-scripts/root-show-hide-all.json" --save "$work/root.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/root.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'root Show All / Hide All driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Hide All Root: kept 1 following Show When: Right:1' 'Hide All leaves Right:1 to its Show When'
ui_expect_log 'All Root: hidden (3)' 'Hide All hides the root body, Left:1 and Middle:1'
ui_expect_log 'Undo: Hide All' 'Hide All is one undo step'
ui_expect_log 'All Root: shown (3)' 'Show All shows them again'
ui_expect_log 'Undo: Show All' 'Show All is one undo step'
ui_expect_log 'All nested Root: shown (6)' 'Show All, Including Nested shows every level'
ui_expect_log 'All nested O1/O2: shown (3)' 'on Inner:1 it shows Left:1, Inner:1 and its body'
ui_expect_log 'Undo: Show All, Including Nested' 'Show All, Including Nested is one undo step'
ui_expect_log 'TestDriver: done' 'root Show All and Hide All'
ui_finish 'UI root Show All / Hide All'
