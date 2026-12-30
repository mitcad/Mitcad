#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingStructureParts.cpp app/commands/WingStructurePartsDefinition.cpp app/commands/WingStructureInputs.cpp
# check-all sources: app/commands/WingStructureCommand.cpp app/commands/WingStructureDefinition.cpp
# check-all sources: app/files/WingPartsDialog.cpp app/files/MainWindowWingParts.cpp core/model-api/src/wing_production.rs
# check-all sources: tools/ui-scripts/wing-production.mitcad-ui tools/ui-scripts/wing-production-edit.mitcad-ui
# check-all sources: tools/ui-scripts/wing-production.json tools/ui-scripts/wing-production-parts.json
# What a wing has round its ribs and spars, and the list of its parts
# (mitcad#7785), in two starts on designs mitcad-cli makes: edge stock, a
# skin, openings, a joint and an aileron made in the Wing Structure panel in
# the Floating layout (Cancel, a finding, OK, the files and nests of Wing
# Parts, Undo, saved and opened again), and stored ones edited in the Docked
# layout. The shared steps are tools/ui-scripts/wing-production.mitcad-ui and
# wing-production-edit.mitcad-ui; the Windows twin is
# tools/ui-windows-wing-production-test.ps1, the macOS one
# tools/ui-macos-wing-production-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wing-production-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-wing-production.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
ui_start_display

# design COMMANDS SAVED [cli arguments]: a design of tools/ui-scripts.
design() {
  local commands=$1 saved=$2
  shift 2
  "$CLI" run "$here/ui-scripts/$commands" "$@" --save "$saved" > "$work/cli.log" 2>&1 || {
    cat "$work/cli.log" >&2
    ui_fail "mitcad-cli did not make the design of $commands"
    exit 1
  }
}

# production NAME SCRIPT MESSAGE [app arguments]: a script's steps in one layout.
production() {
  local name=$1 script=$2 message=$3
  shift 3
  echo "=== Wing production, $name"
  export MITCAD_TEST_WORK=$work/$name MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$MITCAD_TEST_WORK/wing-production.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the wing driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Wing|wing' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: $message"
}

mkdir -p "$work/Floating/parts" "$work/Docked"
design wing-production.json "$work/Floating/wing-production.mitcad"
production "Floating" wing-production.mitcad-ui \
  "the parts round the ribs made in the panel, listed, written, nested, undone and saved" --chrome=floating
if ui_layout_part docked; then
  design wing-production.json "$work/Docked/ribs.mitcad"
  design wing-production-parts.json "$work/Docked/wing-production.mitcad" --open "$work/Docked/ribs.mitcad"
  production "Docked" wing-production-edit.mitcad-ui \
    "stored parts edited, canceled, kept and undone" --chrome=docked
fi
ui_finish 'UI wing production'
