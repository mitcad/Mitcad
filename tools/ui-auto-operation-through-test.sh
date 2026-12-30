#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model-commands/src/document/auto_operation.rs app/framework/CommandSessionAuto.cpp
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/ManipulatorOverlay.cpp tools/cli
# check-all sources: tools/ui-scripts/auto-operation-through.mitcad-ui tools/ui-scripts/auto-operation-through.json
# Extrude's automatic operation decided at the tool's start (mitcad#4284,
# GitHub #1445) through the real UI, the input script
# tools/ui-scripts/auto-operation-through.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/auto-operation-through.json): a new
# Extrude of a circle on a plate's top face is Join going up; its arrow
# dragged down through the plate and out of its far side makes it Cut with
# the cut previewed, dragged back up Join again, down again Cut; Extent All
# keeps the side (the negative distance goes into Flip, mitcad#4566) and
# stays Cut, Distance again and All again too, and OK cuts a hole through
# the plate.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-auto-operation-through-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-auto-operation-through.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/auto-operation-through.mitcad-ui
"$cli" run "$here/ui-scripts/auto-operation-through.json" --save "$work/auto-operation-through.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/auto-operation-through.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Extrude auto operation through driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'A new Extrude dragged through a plate: Join up, Cut through, Join back, Cut, Extent All keeps Cut, and OK'
ui_finish 'UI Extrude auto operation through'
