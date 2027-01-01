#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp
# check-all sources: app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp
# check-all sources: app/view/PickFaceGlide.cpp app/OcctViewer.cpp app/webbrowser/MainWindowComponentWeb.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Selection.cpp app/browser/BrowserController.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp app/MainWindow.cpp
# check-all sources: core/model-build core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-setup.mitcad-ui tools/ui-scripts/build-mount-setup.json
# check-all sources: tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# Mount Component of a component of the design without its mount setup
# (mitcad#4533) through the real UI, the input script
# tools/ui-scripts/build-mount-setup.mitcad-ui (the Windows and macOS tests'
# too), with the side-middle test's library of one synthetic 20x40 profile
# made here and fetched from a local git repository. The view for the mount
# face (mitcad#7326): it goes to the plate alone, 45 degrees to its largest
# face, and back exactly after Esc and after the face click, also when the
# user has orbited in between; then the plate is set up and mounted, and one
# undo takes it back. In the Floating layout, the panel over the view:
# ui-build-mount-web checks the view in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-setup-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount-setup.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$lib" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }

# The library: the profile's design and the manifest, tagged and fetched.
"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null ||
  { ui_fail 'library init'; exit 1; }
mkdir -p "$lib/profiles"
"$cli" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; exit 1; }
cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json"
g add -A
g commit -q -m 'Test part'
g tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || { ui_fail 'library fetch'; exit 1; }

# The design: the upright and the plate.
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-setup.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-mount-setup.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-setup.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$work/build-mount-setup.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'mount setup driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'the view for the mount face: 45.0 degrees to its face' 'the view goes to the plate for its mount face'
ui_expect_log 'mount face picked, 4 hole(s) of its most common size' 'the face pick picks its four holes'
ui_expect_log 'the view goes back to where it was' 'the view goes back after the face'
ui_expect_log 'mounted, 4 hole(s), 0 hardware' 'the plate set up and mounted with its four holes'
ui_expect_log 'TestDriver: done' 'a plate without its setup mounted on a profile side'
ui_finish 'UI Mount Component of a component without its setup'
