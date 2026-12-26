#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ShaftGrooveCommands.cpp core/model/src/features/shaft_groove.rs core/model-leaves/src/features/shaft_groove app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-leaves/data/shaft_grooves.json core/model-api/src/shaft_grooves.rs
# check-all sources: tools/ui-scripts/shaft-groove.mitcad-ui tools/ui-scripts/shaft-groove.json
# Shaft Groove (mitcad#6397) through the real UI, in the Floating and the
# Docked layout: the shared input script
# tools/ui-scripts/shaft-groove.mitcad-ui (also run by
# tools/ui-windows-shaft-groove-test.ps1 and
# tools/ui-macos-shaft-groove-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/shaft-groove.json). A ring's groove by the shaft's
# diameter, a keyway on the same shaft, a diameter without a ring, the ring's
# groove edited, and two hubs' keyways edited, which keep their mates.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shaft-groove-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-shaft-groove.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/shaft-groove.mitcad-ui
ui_start_display

# run <name> <chrome>: the shared steps on a design of its own.
run() {
  local name=$1 files=$work/$2
  echo "--- $name"
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/shaft-groove.json" --save "$files/shaft-groove.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome="$2" --open "$files/shaft-groove.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the shaft-groove driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added shaft groove \(DIN 471, size 25\)' "$name: the ring's groove was added"
  ui_expect_log 'Added shaft groove \(DIN 6885-1, size 8\)' "$name: the keyway was added"
  ui_expect_log 'TestDriver: done' "$name: every step of the script"
}

run "Floating" floating
run "Docked" docked
ui_finish 'UI shaft-groove'
