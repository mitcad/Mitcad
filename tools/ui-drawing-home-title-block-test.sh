#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowStart.cpp app/files/StartPage.cpp app/files/MainWindowProjects.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/drawings/TitleBlockEditor.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/tutorials/MainWindowTutorials.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-home-title-block.mitcad-ui tools/ui-scripts/drawing-title-block-sheets.json
# A drawing left while its title block is edited with changes (mitcad#6417,
# GitHub mitcad/Mitcad#1890) through the real UI, the shared input script
# tools/ui-scripts/drawing-home-title-block.mitcad-ui (also run by
# tools/ui-windows-drawing-home-title-block-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-title-block-sheets.json), in the
# Floating and the Docked layout, which put the panels away in ways of their
# own: Home, the commands that show the Start page, a command of the 3D view,
# another workspace and Close Drawing ask first; Keep Editing leaves the
# editor on with the change, Discard Changes goes on; an unchanged title
# block is not asked about.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-home-title-block-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-home-title-block.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_PROJECTS_DIR=$work/projects
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-home-title-block.mitcad-ui
mkdir -p "$MITCAD_PROJECTS_DIR"
"$cli" run "$here/ui-scripts/drawing-title-block-sheets.json" --save "$work/sheets.mitcad" || exit 1
# The project that Open Project… asks for.
"$cli" project init "$MITCAD_PROJECTS_DIR/Bench" --author 'Ada Tester <ada@example.invalid>' || exit 1
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/sheets.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: a changed title block is asked about before the drawing is left, an unchanged one is not"
done
ui_finish 'UI drawing: a title block being edited is not dropped unasked'
