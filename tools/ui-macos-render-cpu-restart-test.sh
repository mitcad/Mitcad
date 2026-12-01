#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A render thread exception stops the Automatic worker; the Qt frontend
# restarts on the CPU using the shared UI scenario (mitcad#2686).
# Usage: tools/ui-macos-render-cpu-restart-test.sh <app> <worker> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo "usage: $0 <app> <worker> <output>" >&2
  exit 2
fi
ui_init "$1" "$3"
[ -x "$2" ] || { echo "FAIL: render worker not executable: $2" >&2; exit 1; }
worker_dir=$(cd "$(dirname "$2")" && pwd) || exit 1
# Exercise the built QProcess worker and its restart on CPU.
export MITCAD_RENDER_WORKER=$worker_dir/$(basename "$2")
export MITCAD_RENDER_TEST_THREAD_EXCEPTION=bad_alloc
export MITCAD_RENDER_SAMPLES=8
export MITCAD_TEST_INPUT=$here/ui-scripts/render-cpu-restart.mitcad-ui
export MITCAD_TEST_STEP_MS=100

UI_TIMEOUT=180
ui_run_app render-cpu-restart --ui=qt --chrome=floating --no-recovery --no-mcp --demo
ui_expect_log '^TestDriver: done' 'the CPU restart scenario completed'
ui_expect_no_log 'TestDriver: FAIL' 'all driver assertions passed'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI render CPU restart (mitcad#2686)'
