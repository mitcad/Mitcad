#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ProfilePicks.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionAuto.cpp
# check-all sources: app/browser/BrowserPanel.cpp core/model/src/sheet.rs core/model/src/sheet/rederive.rs
# check-all sources: core/model/src/document/flat_patterns.rs tools/cli
# check-all sources: core/model-commands/src/document/auto_operation.rs
# check-all sources: tools/ui-scripts/sheet-cut-start.mitcad-ui tools/ui-scripts/sheet-cut-start.json
# Extrude Cut on a sheet metal flange through the real panel (mitcad#7363,
# GitHub mitcad/Mitcad#2032), the input script
# tools/ui-scripts/sheet-cut-start.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-cut-start.json): the Cut starts with the
# sketch's cutouts, a cut that leaves pieces without sheet metal warns in
# its preview, and the Browser marks those pieces.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-cut-start-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-cut-start.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-cut-start.mitcad-ui
"$cli" run "$here/ui-scripts/sheet-cut-start.json" --save "$work/sheet-cut-start.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sheet-cut-start.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet cut start driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Extrude Profiles: the cutouts of F12 taken, 2 areas' 'the Cut starts with the cutouts'
ui_expect_log 'Browser level Root/Bodies/Strip right: warning' 'the Browser marks a piece without its sheet metal'
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish 'UI Extrude Cut on a sheet metal flange'
