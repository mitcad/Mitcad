#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FaceDimensionCommands.cpp app/commands/ModifyCommands.cpp core/model/src/features/rounding_radius.rs geometry/src/rounding_radius.cpp core/cpp/bridge/rounding_radius.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/fillet-radius.mitcad-ui tools/ui-scripts/fillet-radius.json
# Fillet Radius (mitcad#8202) through the real UI, in the Floating and the
# Docked layout: the shared input script tools/ui-scripts/fillet-radius.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/fillet-radius.json).
# Radial Dimension names Fillet Radius for a rounding; the panel starts with
# the picked rounding's radius, sets it, and is edited from the timeline and
# undone, with the volumes the script works out.
#
# Its pictures stay in build/ui-fillet-radius${UI_PASS_SUFFIX-}, overwritten by the next run.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-radius-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-radius.mitcad-ui
ui_start_display

# radius LAYOUT: the script's steps in one layout, on a new copy of the
# design in a folder of its own.
radius() {
  echo "=== Fillet Radius, $1"
  # Work folder in the build tree, read after the run: its pictures are for a
  # person to look at.
  local work=$root/build/ui-fillet-radius${UI_PASS_SUFFIX-}/$1
  mkdir -p "$work"
  ui_clear_design_locks "$work"
  export MITCAD_TEST_WORK=$work
  "$cli" run "$here/ui-scripts/fillet-radius.json" --save "$work/fillet-radius.mitcad" > "$work/cli.log" 2>&1 || {
    cat "$work/cli.log"
    ui_fail "$1: mitcad-cli: the body"
    exit 1
  }
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/fillet-radius.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the Fillet Radius driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: every step of the script"
}

radius floating
if ui_layout_part docked; then
  radius docked
fi
ui_finish 'UI Fillet Radius'
