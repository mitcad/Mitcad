#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/CommandSupport.cpp app/commands/OperationFields.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/BrowserController.cpp
# check-all sources: core/model/src/features/areas.rs core/model/src/document/made_areas.rs tools/cli
# check-all sources: tools/ui-scripts/area-operations.mitcad-ui tools/ui-scripts/area-operations.json
# New Bodies and New Components of Extrude and Revolve (mitcad#7513) through
# the real UI, the shared input script
# tools/ui-scripts/area-operations.mitcad-ui (also run by
# tools/ui-windows-area-operations-test.ps1 and
# tools/ui-macos-area-operations-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/area-operations.json: two areas that touch and one apart
# in one sketch), Docked and Floating: the whole sketch picked in the
# Browser, New Components, OK: three components in the Browser, one timeline
# cell, one undo; edited to New Bodies and back; a Revolve with New
# Components and one undo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-area-operations-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-area-operations.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/area-operations.mitcad-ui
"$cli" run "$here/ui-scripts/area-operations.json" --save "$work/area-operations.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display

for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  echo "--- The $layout layout"
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/area-operations.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: a component and a body of each area, by Extrude and Revolve"
done
ui_finish "UI New Bodies and New Components of Extrude and Revolve"
