#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/render-cpu-restart.mitcad-ui
# A render thread exception stops the Automatic worker; Rendered restarts
# on the CPU and shows the reason before presenting a frame (mitcad#2686).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

worker_dir=$(cd "$(dirname "$UI_APP")" && pwd) || exit 1
export MITCAD_RENDER_WORKER=$worker_dir/mitcad-render
[ -x "$MITCAD_RENDER_WORKER" ] || ui_fail "render worker not executable: $MITCAD_RENDER_WORKER"
export MITCAD_RENDER_TEST_THREAD_EXCEPTION=bad_alloc
export MITCAD_RENDER_SAMPLES=8
export MITCAD_TEST_INPUT=$here/ui-scripts/render-cpu-restart.mitcad-ui
export MITCAD_TEST_STEP_MS=100

ui_start_display
ui_start_app --ui=qt --chrome=floating --no-mcp --demo
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
if kill -0 "$UI_RUNNER" 2> /dev/null; then
  ui_fail 'render CPU restart driver timed out'
fi
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the CPU restart scenario completed'
ui_finish 'UI render CPU restart (mitcad#2686)'
