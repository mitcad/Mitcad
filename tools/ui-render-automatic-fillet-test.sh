#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/render-automatic-fillet.mitcad-ui tools/ui-scripts/render-automatic-fillet.json
# The Rendered view on the reported scene (mitcad#2686) through the real UI:
# the shared input script tools/ui-scripts/render-automatic-fillet.mitcad-ui
# on the design mitcad-cli makes (tools/ui-scripts/render-automatic-fillet.json:
# a rectangle extruded, one edge filleted). Rendered with Automatic renders
# all its samples on Automatic's device without a worker stop, a renderer
# thread failure or a CPU fallback; then with the CPU chosen explicitly;
# then the design is unchanged and pickable. The test prints the render
# and denoising devices both choices used. Windows twin:
# tools/ui-windows-render-automatic-fillet-test.ps1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-automatic-fillet-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
worker_dir=$(cd "$(dirname "$UI_APP")" && pwd) || exit 1
export MITCAD_RENDER_WORKER=$worker_dir/mitcad-render
[ -x "$MITCAD_RENDER_WORKER" ] || ui_fail "render worker not executable: $MITCAD_RENDER_WORKER"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-render-automatic-fillet.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/render-automatic-fillet.mitcad-ui
export MITCAD_RENDER_SAMPLES=8
"$cli" run "$here/ui-scripts/render-automatic-fillet.json" --save "$work/render-automatic-fillet.mitcad" ||
  ui_fail 'the design was not made'
ui_start_display
ui_start_app --ui=qt --chrome=floating --no-mcp --open "$work/render-automatic-fillet.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'render automatic fillet driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
# The devices of both choices, for the verification record.
grep -E '^Render (device|diagnostics|denoising diagnostics|worker thread failure): ' "$UI_LOG" | sed 's/^/     /'
ui_expect_log 'TestDriver: done' 'Automatic and the CPU each rendered the extruded and filleted rectangle'
ui_expect_log 'asked for auto); devices: ' 'Automatic chose a device'
ui_expect_log 'asked for cpu); devices: ' 'the CPU baseline rendered'
grep -q '^Render worker stopped' "$UI_LOG" && ui_fail 'the render worker stopped'
ui_finish 'UI render automatic fillet (mitcad#2686)'
