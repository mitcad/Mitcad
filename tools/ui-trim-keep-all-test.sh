#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/trim_surface.rs geometry/src/surface_edits.cpp
# check-all sources: tools/ui-scripts/trim-keep-all.mitcad-ui tools/ui-scripts/trim-keep-all.json
# Trim's Keep through the real UI (mitcad#8120, GitHub mitcad/Mitcad#2148),
# in the Floating and the Docked layout: a saved trim of one side switched to
# All Pieces without a click on the surface keeps both; opened again it shows
# All Pieces; Selected with no pick asks for one and cannot be confirmed
# (tools/ui-scripts/trim-keep-all.mitcad-ui on the design mitcad-cli makes,
# tools/ui-scripts/trim-keep-all.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-trim-keep-all-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-trim-keep-all.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/trim-keep-all.mitcad-ui
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  design=$work/trim-keep-all-$chrome.mitcad
  "$cli" run "$here/ui-scripts/trim-keep-all.json" --save "$design" || exit 1
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "trim keep all driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "Trim's Keep: All Pieces and Selected ($chrome)"
done
ui_finish 'UI trim keep all'
