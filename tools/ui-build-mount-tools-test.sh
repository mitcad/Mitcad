#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/webbrowser/MainWindowComponentWeb.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/browser/TimelineWidget.cpp app/browser/ReplaceComponentDialog.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/MainWindow.cpp
# check-all sources: app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp
# check-all sources: app/view/PickFaceGlide.cpp app/framework/CommandSession.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: core/model-build/src/mount.rs core/model-api/src/build.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-tools.mitcad-ui tools/ui-scripts/build-mount-tools.json
# check-all sources: tools/ui-scripts/build-mount-tools-bracket.json tools/ui-scripts/build-side-middle-profile.json
# check-all sources: tools/ui-scripts/build-side-middle-library.json
# Mount Component's tools (mitcad#4374) through the real UI, the input
# script tools/ui-scripts/build-mount-tools.mitcad-ui, with a test library
# made here with mitcad-cli (no supplier's files) and fetched from a local
# git repository: the side-middle test's 20x40 profile and a bracket with
# its mount setup. The panel's Source From Library... inserts the bracket
# as a copy and it is mounted on the upright's side; a linked point moved
# before the mount's joint marks the mount out of date in the Browser and
# the timeline, and Bring the Holes Along (the Browser row's menu, then
# the timeline cell's) brings the holes along; Replace Component with a
# plate of the design without a mount setup opens Mount Setup, whose
# picks set it up and replace; the view goes to the replacement's largest
# face for its mount face and back (mitcad#7326).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-tools-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount-tools.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the profile and the bracket, tagged and fetched.
"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null || ui_fail 'library init'
mkdir -p "$lib/profiles"
"$cli" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; }
cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json"
"$cli" run "$here/ui-scripts/build-mount-tools-bracket.json" --save "$work/bracket.mitcad" \
  > "$work/bracket.log" 2>&1 || { cat "$work/bracket.log"; ui_fail 'mitcad-cli: the bracket'; }
"$cli" library add "$lib" "$work/bracket.mitcad" --id bracket --name Bracket --designation Bracket \
  --category brackets > /dev/null || ui_fail 'library add bracket'
g "$lib" add -A
g "$lib" commit -q -m 'Test parts'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'

# The design: the upright and the plate.
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-tools.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-mount-tools.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-tools.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-mount-tools.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'mount tools driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Mount Component: library part bracket inserted as ' 'From Library inserts the bracket as a copy'
ui_expect_log 'mounted, 4 hole(s), 0 hardware' 'the library bracket mounted with its four holes'
ui_expect_log 'Browser holes out of date Root/' 'the Browser marks the mount out of date'
ui_expect_log 'Timeline holes out of date: ' 'the timeline marks its points and holes'
ui_expect_log 'Bring the Holes Along of ' 'Bring the Holes Along brings them along'
ui_expect_log 'Command Mount Setup started' 'Replace with a plate without a setup opens Mount Setup'
ui_expect_log 'set up with 4 hole(s) and replaced' 'Mount Setup sets the plate up and replaces'
ui_expect_log 'TestDriver: done' 'the Source row, Bring the Holes Along and Mount Setup'
ui_finish 'UI Mount Component tools'
