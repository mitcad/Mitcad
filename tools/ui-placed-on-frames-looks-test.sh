#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/TexturedBody.hpp app/view/InstancedCopies.cpp
# check-all sources: app/view/ViewController.cpp app/library/PlacedLooks.cpp app/commands/MountCommands.cpp
# check-all sources: app/MainWindow.cpp app/framework/CommandSession.cpp app/framework/Appearances.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: core/model/src/document/mounts.rs core/model/src/document/linked_looks.rs tools/cli
# check-all sources: tools/ui-scripts/placed-on-frames.mitcad-ui tools/ui-scripts/placed-on-frames.json
# check-all sources: tools/ui-scripts/placed-on-frames-block.json
# Placed components keep their appearances in the shaded view while the
# next ones are placed on their mount frames (mitcad#6848) through the real
# UI, the shared input script tools/ui-scripts/placed-on-frames.mitcad-ui
# (also run by tools/ui-windows-placed-on-frames-looks-test.ps1): with two
# libraries of a synthetic component of two bodies made here (mitcad-cli)
# and fetched from local git repositories, one component, another on its
# mount frame and the first once more on that one's, View > Component
# Colors on and off, one hidden and shown again; after each step the color
# of the object that draws each body, instanced copies too, and the pixels
# on the parts. One app start.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-placed-on-frames-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-placed-on-frames.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# add_block <library> <id> <name> <sed expression>: the component's design
# with the expression's change, added to the library.
add_block() {
  sed "$4" "$here/ui-scripts/placed-on-frames-block.json" > "$work/$2.json"
  "$cli" run "$work/$2.json" --save "$work/$2.mitcad" > "$work/$2.log" 2>&1 ||
    { cat "$work/$2.log"; ui_fail "mitcad-cli: $2"; }
  "$cli" library add "$work/$1" "$work/$2.mitcad" --id "$2" --name "$3" --designation "$3" --category blocks \
    > /dev/null || ui_fail "library add $2"
}

# tag_and_fetch <library>
tag_and_fetch() {
  g "$work/$1" add -A
  g "$work/$1" commit -q -m 'Test designs'
  g "$work/$1" tag v1.0.0
  "$cli" library fetch "$work/$1" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail "library fetch $1"
}

"$cli" library init "$work/test-stack" --id test-stack --name "Test stack" --license MIT > /dev/null ||
  ui_fail 'library init test-stack'
"$cli" library init "$work/test-other" --id test-other --name "Test other" --license MIT > /dev/null ||
  ui_fail 'library init test-other'
add_block test-stack post Post ''
add_block test-other block Block 's|\[0.8, 0.2, 0.2\]|[0.8, 0.8, 0.2]|'
tag_and_fetch test-stack
tag_and_fetch test-other
design=$work/placed-on-frames.mitcad
"$cli" run "$here/ui-scripts/placed-on-frames.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_LOG_BODY_LOOKS=1
# Bodies quick to draw are set aside too when they leave the view.
export MITCAD_TEST_PARK_MIN_DRAW_MS=0
export MITCAD_TEST_INPUT=$here/ui-scripts/placed-on-frames.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'every body in its own look after each component placed on a mount frame'
ui_finish "UI placed components keep their looks"
