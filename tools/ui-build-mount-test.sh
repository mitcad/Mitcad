#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp
# check-all sources: app/framework/Selection.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverOrbitCenter.cpp
# check-all sources: core/model/src/build core/model/src/document/mount_setup.rs core/model/src/features/joint.rs
# check-all sources: core/model-build core/model-api/src/build.rs core/vcs/src/library tools/cli
# check-all sources: app/library/PartPicker.cpp app/library/PlacedLooks.cpp app/build/MainWindowMountView.cpp
# check-all sources: tools/ui-scripts/build-mount.mitcad-ui tools/ui-scripts/build-mount.json
# check-all sources: tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-mount-library.json
# check-all sources: tools/ui-scripts/build-mount-cap-screw.json tools/ui-scripts/build-mount-slot-screw.json
# Mount Component (mitcad#4345) through the real UI, the input script
# tools/ui-scripts/build-mount.mitcad-ui, with a library of the side-middle
# test's synthetic BUILD profile (20x40), a cap screw, which Screw offers,
# and a slot screw, which it does not (made here with mitcad-cli; no
# supplier's files), fetched from a local git repository, and a design of
# one profile standing and a bracket with its mount setup beside it: a
# click on the bracket, then on the profile's side, previews
# four drilled M5 clearance holes; Mount puts the bracket on the side and
# cuts the holes into the profile; one undo takes it back. The camera never
# moves for a component with its mount setup (mitcad#7326).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the parts' designs and the manifest, tagged and fetched.
"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null || ui_fail 'library init'
mkdir -p "$lib/profiles" "$lib/fasteners"
"$cli" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; }
for screw in cap slot; do
  "$cli" run "$here/ui-scripts/build-mount-$screw-screw.json" --save "$lib/fasteners/$screw-screw-test.mitcad" \
    > "$work/$screw-screw.log" 2>&1 || { cat "$work/$screw-screw.log"; ui_fail "mitcad-cli: the $screw screw"; }
done
cp "$here/ui-scripts/build-mount-library.json" "$lib/mitcad-library.json"
g "$lib" add -A
g "$lib" commit -q -m 'Test parts'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'

# The design: the upright and the bracket.
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-mount.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-mount.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'mount driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'has its mount setup' 'a bracket with its mount setup needs no setup picks'
ui_expect_log 'drill M5, drill M5, drill M5, drill M5' 'the preview lists four drilled M5 clearance holes'
ui_expect_log 'mounted, 4 hole(s), 0 hardware' 'the bracket mounted with its four holes'
ui_expect_log 'TestDriver: done' 'a bracket mounted on a profile side'
ui_finish 'UI Mount Component'
