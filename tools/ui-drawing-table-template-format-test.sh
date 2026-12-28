#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingWorkspace.hpp app/drawings/DrawingTools.cpp
# check-all sources: core/model-api/src/drawing_table_formats.rs core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_tables.rs
# check-all sources: core/model/src/drawing/template_def.rs core/model-leaves/src/drawing/tables_def.rs
# check-all sources: tools/ui-scripts/drawing-table-template-format.mitcad-ui tools/ui-scripts/drawing-table-template-format.json
# A table's format kept in the sheet template (mitcad#5676, GitHub
# mitcad/Mitcad#1780) through the real UI, the input script
# tools/ui-scripts/drawing-table-template-format.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-table-template-format.json: a
# formatted Bill of Materials and a plain one on an ISO A3 sheet), run
# twice: in the Docked layout and in the Floating one. A table's context
# menu has Save Format to Template and Apply Template Format, disabled
# while the template keeps no format; the first keeps the formatted
# table's format in the template, the second gives it to the plain table,
# each in one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-table-template-format-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-table-template-format.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-table-template-format.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-table-template-format.json" --save "$work/format.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/format.mitcad" "$work/format-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/format-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "table template format driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Context menu: Save Format to Template | Apply Template Format (disabled) | Add Missing Balloons' \
    "$layout: Apply Template Format disabled while the template keeps no format"
  ui_expect_log 'Drawing table format saved to template: 1 parts_list' "$layout: the format kept in the template"
  ui_expect_log 'Drawing table format applied from template: 2 parts_list' "$layout: the format given to table 2"
  ui_expect_log 'Drawing table 2 header drawn: row bottom, bold' "$layout: table 2 has the template's header row"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating --chrome=floating
ui_finish 'UI drawing table template format'
