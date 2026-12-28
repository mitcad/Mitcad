#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/MainWindowMountView.cpp
# check-all sources: app/view/PickFaceView.cpp app/view/PickFaceView.hpp app/view/PickFaceGlide.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/build-mount-view-looks.mitcad-ui tools/ui-scripts/build-mount-view-looks.json
# check-all sources: tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# Pictures of the view Mount Component goes to while it asks for a mount face
# (mitcad#7326), for a look review: a synthetic plate, angle bracket, motor
# and bearing housing without a mount setup, in the Docked layout (the panel
# beside the view) and the Floating one (over it), one app start each:
#   before-<layout>.png and plate-, bracket-, motor-, housing-<layout>.png
# in ui-build-mount-view-looks of MITCAD_UI_LOG_DIR when that is given, else
# in the test's work folder. The input script,
# tools/ui-scripts/build-mount-view-looks.mitcad-ui, checks each view's angle
# to the largest face, its size and the way back; here each picture is there
# and differs from the design before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-view-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount-view-looks.XXXXXX") || exit 2
trap ui_cleanup EXIT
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

# The design: the profile and the four components.
design=$work/build-mount-view-looks.mitcad
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-view-looks.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }

pictures=$work
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-build-mount-view-looks
  mkdir -p "$pictures"
fi
started=$work/started.stamp
touch "$started"
export MITCAD_TEST_WORK=$pictures
export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-view-looks.mitcad-ui
ui_start_display
for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  export MITCAD_TEST_LAYOUT=$layout
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=$layout --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($layout)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the plate, the bracket, the motor and the housing ($layout)"
done
for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  for picture in before plate bracket motor housing; do
    file=$pictures/$picture-$layout.png
    { [ -s "$file" ] && [ "$file" -nt "$started" ]; } || { ui_fail "no picture $picture-$layout.png"; exit 1; }
    echo "ok   $file"
    if [ "$picture" != before ] && cmp -s "$file" "$pictures/before-$layout.png"; then
      ui_fail "$picture-$layout.png shows the design before"
      exit 1
    fi
  done
done
ui_finish 'UI pictures of the view for a mount face'
