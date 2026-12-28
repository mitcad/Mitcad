#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate core/gpu core/fea/src/gpu core/fea/src/compute.rs core/fea/src/solver.rs
# check-all sources: core/model/src/simulation/problem.rs core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-gpu-full.mitcad-ui tools/ui-scripts/simulate-gpu-full.json
# check-all here only: the cluster nodes have no Vulkan driver, so no adapter to be full
# Solving studies that the GPU's memory does not hold (mitcad#7295, GitHub
# mitcad/Mitcad#2020): the input script
# tools/ui-scripts/simulate-gpu-full.mitcad-ui on the reported block with
# coarse meshes (tools/ui-scripts/simulate-gpu-full.json). In one application:
# a study neither the GPU nor the computer holds, refused in words; one the
# CPU solves in the GPU's place, which the message, Results and Show Mesh say;
# and one solved on the GPU after both. The faults are planned
# (core/gpu/src/testing.rs), so they do not depend on the memory free.
#
# Without a GPU adapter, an emulated one counting, the test says so and exits
# 77 (skipped).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-gpu-full-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-gpu-full
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-gpu-full.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-gpu-full.json" --save "$WORK/gpu-full.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
export MITCAD_GPU_TEST_ANY=1
"$CLI" simulate "$WORK/gpu-full.mitcad" OnGpu > "$WORK/adapter.json" 2> "$WORK/adapter.log" ||
  { cat "$WORK/adapter.log"; ui_fail "the study was not solved without a fault"; exit 1; }
if grep -q '"device":"CPU"' "$WORK/adapter.json"; then
  echo "skipped: no GPU adapter on this machine, not even an emulated one"
  exit 77
fi
# In the order they are met: the columns are copied before the values.
export MITCAD_GPU_TEST_FAULT=memory:fea_columns,memory:cpu,lost:fea_values
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/gpu-full.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver of the full GPU timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver of the full GPU failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' \
  "a study refused, one solved on the CPU in the GPU's place, one on the GPU after them"
ui_finish "UI Simulate: studies the GPU's memory does not hold"
