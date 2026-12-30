#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingStructureParts.cpp app/commands/WingStructurePartsDefinition.cpp app/commands/WingStructureInputs.cpp
# check-all sources: app/commands/WingStructureCommand.cpp app/commands/WingStructureDefinition.cpp
# check-all sources: app/files/WingPartsDialog.cpp app/files/MainWindowWingParts.cpp core/model-api/src/wing_production.rs
# check-all sources: tools/ui-scripts/wing-production.mitcad-ui tools/ui-scripts/wing-production-edit.mitcad-ui
# check-all sources: tools/ui-scripts/wing-production.json tools/ui-scripts/wing-production-parts.json
# What a wing has round its ribs and spars, and the list of its parts
# (mitcad#7785), in the macOS VM, as tools/ui-wing-production-test.sh does on
# Linux: the shared steps tools/ui-scripts/wing-production.mitcad-ui in the
# Floating layout and wing-production-edit.mitcad-ui in the Docked one.
# Usage: tools/ui-macos-wing-production-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-wing-production-test.sh <app> <mitcad-cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=120
mkdir -p "$UI_OUT/files"
# The designs and files of this run in a folder of their own: an older run's stay.
work=$(mktemp -d "$UI_OUT/files/run.XXXXXX")
mkdir -p "$work/floating/parts" "$work/docked"
{
  "$2" run "$here/ui-scripts/wing-production.json" --save "$work/floating/wing-production.mitcad" &&
    "$2" run "$here/ui-scripts/wing-production-parts.json" --open "$work/floating/wing-production.mitcad" \
      --save "$work/docked/wing-production.mitcad"
} > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  script=wing-production.mitcad-ui
  [ "$chrome" = floating ] || script=wing-production-edit.mitcad-ui
  MITCAD_TEST_WORK=$work/$chrome MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    ui_run_app "wing-production-$chrome" --ui=qt --no-native-dialogs --no-recovery --no-mcp --chrome="$chrome" \
    --open "$work/$chrome/wing-production.mitcad"
  ui_expect_log '^TestDriver: done' "a wing's parts made or edited in its panel and listed ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed wing production assertion ($chrome)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: wing production'
