#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MidsurfaceCommands.cpp core/model/src/features/midsurface.rs geometry/src/midsurface.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/midsurface.mitcad-ui tools/ui-scripts/midsurface.json
# Midsurface (mitcad#2643) through the real UI: the shared input script
# tools/ui-scripts/midsurface.mitcad-ui (also run by
# tools/ui-windows-midsurface-test.ps1 and tools/ui-macos-midsurface-test.sh)
# on a shelled box that mitcad-cli makes (tools/ui-scripts/midsurface.json).
# The body picked in the browser, the mid-surface added with its patches 2
# thick; the walls made 3 thick and the patches following; the feature
# reopened.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-midsurface-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-midsurface.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/midsurface.mitcad-ui
design=$work/midsurface.mitcad
"$cli" run "$here/ui-scripts/midsurface.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'midsurface driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added midsurface with 0 face pairs' 'the mid-surface was added'
ui_expect_log 'TestDriver: done' 'Midsurface (mitcad#2643): every step of the script'
ui_finish 'UI midsurface'
