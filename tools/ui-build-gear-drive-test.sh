#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildGearDriveCommand.cpp app/commands/BuildCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp app/MainWindow.cpp
# check-all sources: core/model-api/src/gear_drives.rs core/model/src/features/gear.rs core/model/src/motion_links.rs
# check-all sources: core/model/src/joints.rs tools/cli tools/ui-scripts/build-gear-drive.json
# check-all sources: tools/ui-scripts/build-gear-drive-planetary.mitcad-ui tools/ui-scripts/build-gear-drive-train.mitcad-ui
# check-all sources: tools/ui-scripts/build-gear-drive-rack.mitcad-ui
# Gear Drive (mitcad#2608, mitcad#2827, mitcad#2932) through the real UI, a shared input script per
# type (tools/ui-scripts/build-gear-drive-<type>.mitcad-ui, also run by
# tools/ui-windows-build-gear-drive-test.ps1 and
# tools/ui-macos-build-gear-drive-test.sh) on a design of one shaft made
# here by mitcad-cli: each drive placed on the shaft's axis by Place On, its
# ratios in the note, a set that cannot be made refused in words, OK making
# it in one undo step; the planetary set also opened again from its selected
# sun and changed in place to other teeth; the worm drive and the crown
# drive made in a housing.
#
# One start for three types: their scripts one after the other, each drive
# undone before the next one's panel opens, from its defaults, on the shaft
# alone. Two tests of this script, by GEAR_DRIVES: this one makes the drives
# of parallel axes and the rack (planetary, train, rack);
# tools/ui-build-gear-drive-angled-test.sh those of crossing axes (bevel,
# worm, crown).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-gear-drive-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
GEAR_DRIVES=${GEAR_DRIVES:-planetary train rack}
work=$(mktemp -d "$root/build/ui-build-gear-drive.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# The design: one shaft.
"$cli" run "$here/ui-scripts/build-gear-drive.json" --save "$work/shaft.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the shaft'; }

# undo_drive TYPE: the steps that take TYPE's drive back (the planetary
# one's change in place first) and clear a selection of it.
undo_drive() {
  local steps=1
  [ "$1" = planetary ] && steps=2
  for _ in $(seq 1 "$steps"); do
    printf '%s\n' mark 'command edit.undo' "wait-log '^Undo: ' 30" 'wait-idle 30'
  done
  # shellcheck disable=SC2016 # ${shaft} is the driver's
  printf '%s\n' focus-main 'key Escape' wait-idle 'expect-undo-depth ${shaft} 0'
}

# The types' scripts as one.
{
  printf '%s\n' "expect-ever 'View area'" wait-idle 'capture-undo-depth shaft'
  before=""
  for type in $GEAR_DRIVES; do
    [ -z "$before" ] || undo_drive "$before"
    cat "$here/ui-scripts/build-gear-drive-$type.mitcad-ui"
    before=$type
  done
} > "$work/drives.mitcad-ui"

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$work/drives.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/shaft.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "gear drive driver timed out ($GEAR_DRIVES)"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
for type in $GEAR_DRIVES; do
  case $type in
  planetary)
    ui_expect_log 'Added gear drive (planetary), ratio 5.333' 'a planetary set made on the shaft'
    ui_expect_log 'Edited gear drive Planetary Drive (planetary), ratio 4.5' 'opened again from its sun and made again'
    ;;
  train)
    ui_expect_log 'Added gear drive (gear_train), ratio 6' 'a compound train made on the shaft'
    ;;
  rack)
    ui_expect_log 'Added gear drive (rack_pinion), travel 125.664 mm per turn' 'a rack and pinion made on the shaft'
    ;;
  bevel)
    ui_expect_log 'Added gear drive (bevel_pair), ratio 1.5' 'a bevel pair made on the shaft'
    ;;
  worm)
    ui_expect_log 'Added gear drive (worm_drive), ratio 30' 'a worm drive made on the shaft in a housing'
    ;;
  crown)
    ui_expect_log 'Added gear drive (crown_drive), ratio 2' 'a crown drive made on the shaft in a housing'
    ;;
  esac
done
ui_expect_log 'TestDriver: done' "the scripts of $GEAR_DRIVES ran to their end"
ui_finish "UI gear drives ($GEAR_DRIVES)"
