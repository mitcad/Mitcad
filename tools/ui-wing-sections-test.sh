#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingCommand.cpp app/commands/WingSections.cpp app/framework/EditedRows.cpp
# check-all sources: core/model/src/features/wing.rs core/model-api/src/wings.rs
# check-all sources: tools/ui-scripts/wing-sections.mitcad-ui tools/ui-scripts/wing-sections-edit.mitcad-ui
# A wing of several sections (mitcad#7196), in two starts: the three-panel
# reference wing with a rounded tip and both halves built in the Floating
# layout (one more section canceled first; the wing against its definition;
# then an elliptical chord and an aligned tip), and a stored one edited in the
# Docked layout (insert, remove, split, duplicate, rename, move, a refused
# split, Cancel, OK, Undo; an elliptical panel split). The selected
# row and its lines in the view go together, and the camera rests through
# the previews. The shared steps are tools/ui-scripts/wing-sections.mitcad-ui
# and wing-sections-edit.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wing-sections-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-wing-sections.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
ui_start_display

# sections NAME SCRIPT MESSAGE [app arguments]: a script's steps in one layout.
sections() {
  local name=$1 script=$2 message=$3
  shift 3
  echo "=== Wing sections, $name"
  export MITCAD_TEST_WORK=$work/$name MITCAD_TEST_INPUT=$here/ui-scripts/$script
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --no-recovery "$@"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the wing driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Wing|wing' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: $message"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  sections "Floating" wing-sections.mitcad-ui \
    "a wing of three sections built in the panel is the one of its definition" --chrome=floating
fi
if ui_layout_part docked; then
  sections "Docked" wing-sections-edit.mitcad-ui \
    "its sections inserted, split, copied, renamed, moved and removed, canceled and kept" --chrome=docked
fi
ui_finish 'UI wing sections'
