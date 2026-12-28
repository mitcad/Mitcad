#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-mount-cell-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MountCard.cpp
# check-all sources: app/browser/MountRows.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowBrowserHover.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/commands/BuildMountCommand.cpp core/model-build/src/mount_sets.rs
# check-all sources: core/model-build/src/mount_dissolve.rs core/model-build/src/mount_cell.rs
# check-all sources: core/model-api/src/build.rs tools/cli tools/ui-scripts/build-mount.json
# check-all sources: tools/ui-scripts/timeline-mount-cell.mitcad-ui tools/ui-scripts/build-side-middle-profile.json
# check-all sources: tools/ui-scripts/build-side-middle-library.json
# A mount's timeline cell (mitcad#4578) through the real UI, the input
# script tools/ui-scripts/timeline-mount-cell.mitcad-ui (the Windows and
# macOS tests' too), on the Mount Component test's design and library: one
# cell for the mount, a click editing it, the list of what it contains over
# the cell, a row's warning, the mount dissolved before its joint is edited
# on its own, Cancel and Undo bringing it back. A test that sources this
# file names another script for the same design in UI_MOUNT_SCRIPT
# (tools/ui-timeline-mount-sets-test.sh, tools/ui-timeline-mount-series-test.sh),
# and another design of tools/ui-scripts in UI_MOUNT_DESIGN
# (tools/ui-timeline-mount-shafts-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-mount-cell-test.sh
set -uo pipefail
script=${UI_MOUNT_SCRIPT:-timeline-mount-cell}
design=${UI_MOUNT_DESIGN:-build-mount}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-$script.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the profile, tagged and fetched.
"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null || ui_fail 'library init'
mkdir -p "$lib/profiles"
"$cli" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; }
cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json"
g "$lib" add -A
g "$lib" commit -q -m 'Test part'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'

# The design: the upright and what is mounted.
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/$design.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/$design.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/$design.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($script)"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
case $script in
timeline-mount-cell)
  ui_expect_log 'Timeline mount Bracket clicked: edit the mount' 'a click on the mount cell edits the mount'
  ui_expect_log 'Mount list shown for Mount Bracket' 'the list of what the mount contains over its cell'
  ui_expect_log 'cancelled: the mount of Bracket is back' 'Cancel in the item panel takes the dissolve back'
  ;;
timeline-mount-sets)
  ui_expect_log 'Timeline mounts of Bracket x5 shown' "the cell's arrow shows each mount"
  ui_expect_log 'Took Bracket (2) out of its set' 'one mount of five taken out'
  ui_expect_log 'Separated the mount of Bracket x5 into features' 'all five separated into features'
  ui_expect_log 'Removed the mount of Bracket x5' 'all five deleted, their components kept'
  ;;
timeline-mount-series)
  ui_expect_log 'joined to the mounts of C2' 'Shift + click on Mount joins the next one'
  ui_expect_log 'Timeline mount Bracket x3 clicked: show each mount' 'a click on the cell shows each mount'
  ;;
timeline-mount-shafts)
  ui_expect_log 'C5 joined to the mounts of C2' 'a bracket joins the shaft mounted before it'
  ui_expect_log 'C4 joined to the mounts of C2' 'a shaft joins them'
  ;;
esac
ui_expect_log 'TestDriver: done' "the steps of $script"
ui_finish "UI $script"
