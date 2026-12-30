#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/LivingHingeCommand.cpp app/commands/ModifyCommands.cpp core/model/src/features/living_hinge.rs core/model-leaves/src/features/living_hinge app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/living-hinge.mitcad-ui tools/ui-scripts/living-hinge.json
# Living Hinge (mitcad#7214) through the real UI, in the Floating and the
# Docked layout: the shared input script tools/ui-scripts/living-hinge.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/living-hinge.json). A rectangle sketched across a plate,
# Living Hinge on it with its angle set along the longer side, the count and
# where the slits close in the message, each Edge Slits choice, a refused Row
# Pitch, the hinge edited from the timeline and undone, with the volumes the
# script works out.
#
# Its pictures stay in build/ui-living-hinge${UI_PASS_SUFFIX-}, overwritten by the next run.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-living-hinge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/living-hinge.mitcad-ui
ui_start_display

# hinge LAYOUT: the script's steps in one layout, on a new copy of the
# design in a folder of its own.
hinge() {
  echo "=== Living Hinge, $1"
  # Work folder in the build tree, read after the run: its pictures are for a
  # person to look at.
  local work=$root/build/ui-living-hinge${UI_PASS_SUFFIX-}/$1
  mkdir -p "$work"
  ui_clear_design_locks "$work"
  export MITCAD_TEST_WORK=$work
  "$cli" run "$here/ui-scripts/living-hinge.json" --save "$work/living-hinge.mitcad" > "$work/cli.log" 2>&1 || {
    cat "$work/cli.log"
    ui_fail "$1: mitcad-cli: the plate"
    exit 1
  }
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/living-hinge.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the Living Hinge driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preview Living Hinge: ok, remark: 60 slits (rows: 20,' "$1: the slits counted in the message"
  ui_expect_log 'Preview Living Hinge tool drawn as: cut' "$1: the slits drawn as a cut"
  ui_expect_log 'Added living hinge (edge slits: run out) in 1 profile' "$1: the hinge was added"
  ui_expect_log 'TestDriver: done' "$1: every step of the script"
}

hinge floating
if ui_layout_part docked; then
  hinge docked
fi
ui_finish 'UI Living Hinge'
