#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandPanel.cpp core/model/src/features/loft.rs core/model/src/features/path.rs
# check-all sources: tools/ui-scripts/surface-loft-chain.mitcad-ui tools/ui-scripts/surface-loft-chain.json
# Surface Loft's Chain Selection on sections (mitcad#4049) through the real
# UI: a sketch line picked as a section with Chain Selection off takes only
# that line, not the line joined to its end; the loft opens in its panel
# again with Chain Selection off and keeps its sections. The input script
# tools/ui-scripts/surface-loft-chain.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/surface-loft-chain.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-loft-chain-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-surface-loft-chain.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-loft-chain.mitcad-ui
design=$work/surface-loft-chain.mitcad
"$cli" run "$here/ui-scripts/surface-loft-chain.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'surface loft chain driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Surface Loft: Chain Selection = off' 'Chain Selection shows with sketch curve sections and turns off'
ui_expect_log 'Added surface loft through 2 sections' 'a section of the picked line alone builds'
ui_expect_log 'Edited F3' 'the loft opens in its panel again with Chain Selection off'
ui_expect_log 'TestDriver: done' 'the surface is one face of one curve per section'
ui_finish 'UI surface loft chain'
