#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: geometry/src/loft.cpp geometry/src/loft_skin.cpp core/model/src/features/loft.rs tools/cli
# check-all sources: tools/ui-scripts/loft-keep-opening.mitcad-ui tools/ui-scripts/loft-keep-opening.json
# The Loft panel's Keep Opening (mitcad#5928) through the real UI: a saved
# loft between two square tubes' ring faces opens in Loft with Keep Opening
# shown below Profiles (hidden while Closed is ticked); ticked, it previews
# and saves "keep_opening": true and the loft is hollow; opened again it
# is loaded ticked and kept; cleared, the loft is filled again and the
# field is left out. The shared input script
# tools/ui-scripts/loft-keep-opening.mitcad-ui (also run by
# tools/ui-windows-loft-keep-opening-test.ps1 and
# tools/ui-macos-loft-keep-opening-test.sh) on a design that mitcad-cli
# makes (tools/ui-scripts/loft-keep-opening.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-loft-keep-opening-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-loft-keep-opening.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/loft-keep-opening.mitcad-ui
design=$work/loft-keep-opening.mitcad
"$cli" run "$here/ui-scripts/loft-keep-opening.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'loft keep opening driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Edited F6' 'the loft between the two faces is edited with Keep Opening'
ui_expect_log 'TestDriver: done' 'hollow with Keep Opening, kept when opened again, filled again when cleared'
ui_finish 'UI loft keep opening'
