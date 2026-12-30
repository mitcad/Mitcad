#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/sheet_cut.rs core/model/src/sheet/folded/cut.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-cut-two-faces.mitcad-ui tools/ui-scripts/sheet-cut-two-faces.json
# Sheet Cut, Type Profiles, on two faces from a sketch between them
# (mitcad#4772, GitHub #1634) through the real UI, the input script
# tools/ui-scripts/sheet-cut-two-faces.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-cut-two-faces.json): a
# U-channel and a sketch on a plane between its flanges; Sheet Cut with
# both flange walls picked as the Face and both bends as Across Bends cuts
# both walls across their bends, and the cut opens again with its two
# faces.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-cut-two-faces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-cut-two-faces.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-cut-two-faces.mitcad-ui
design=$work/sheet-cut-two-faces.mitcad
"$cli" run "$here/ui-scripts/sheet-cut-two-faces.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet cut on two faces driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added Sheet Cut as F8' 'the cut on two faces was added'
ui_expect_log 'Editing F8 with Sheet Cut' 'the cut opened again with its two faces'
ui_expect_log 'TestDriver: done' 'a cut on two faces from a sketch between them, reopened'
ui_finish 'UI sheet cut on two faces'
