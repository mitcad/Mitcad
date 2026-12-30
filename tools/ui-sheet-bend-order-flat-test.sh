#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Bend Order on a Flat Pattern shown in the view (mitcad#3379): the bend
# lines' numbered dots, two of them picked in a new order, the numbers
# following, OK and the order kept (tools/ui-scripts/sheet-bend-order-flat.mitcad-ui).
# check-all sources: app/commands/SheetCommands.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: core/model/src/document/flat_patterns.rs core/model/src/sheet/bend_order.rs
# check-all sources: tools/ui-scripts/sheet-bend-order-flat.mitcad-ui tools/ui-scripts/sheet-bend-order-flat.json
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-bend-order-flat.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-bend-order-flat.mitcad-ui
design=$work/bracket.mitcad
"$cli" run "$here/ui-scripts/sheet-bend-order-flat.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-native-dialogs --no-mcp --open "$design"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Bend Order on the flat pattern timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Bend Order numbers and picks the bend lines of the shown flat pattern'
ui_finish 'UI Bend Order on the flat pattern'
