#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/library/PlacedLooks.cpp app/library/PlacedLooks.hpp
# check-all sources: app/commands/MountCommands.cpp app/framework/CommandSession.cpp app/framework/Appearances.cpp
# check-all sources: app/MainWindow.cpp app/library/PlacingOptions.cpp app/commands/EditOptionsCommand.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: core/model/src/document/mounts.rs core/model/src/document/linked_looks.rs
# check-all sources: core/model/src/document/appearances.rs core/model-api/src/mounts.rs tools/cli
# check-all sources: tools/ui-scripts/placed-appearance.mitcad-ui tools/ui-scripts/placed-appearance-reopened.mitcad-ui
# check-all sources: tools/ui-scripts/placed-appearance.json tools/ui-scripts/placed-appearance-block.json
# A component's own appearance while it is placed and after OK
# (mitcad#6717) through the real UI, the shared input scripts
# tools/ui-scripts/placed-appearance.mitcad-ui and
# placed-appearance-reopened.mitcad-ui (also run by
# tools/ui-windows-placed-appearance-test.ps1), with two libraries of
# synthetic blocks made here (mitcad-cli) and fetched from local git
# repositories, whose appearances of one id have different colours: three
# components inserted one after another, one's material changed while it is
# placed and another's afterwards, and the design saved and opened again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-placed-appearance-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-placed-appearance.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# add_block <library> <id> <name> <sed expression>: the block's design with
# the expression's change, added to the library.
add_block() {
  sed "$4" "$here/ui-scripts/placed-appearance-block.json" > "$work/$2.json"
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

"$cli" library init "$work/test-looks" --id test-looks --name "Test looks" --license MIT > /dev/null ||
  ui_fail 'library init test-looks'
"$cli" library init "$work/test-other" --id test-other --name "Test other" --license MIT > /dev/null ||
  ui_fail 'library init test-other'
add_block test-looks slab Slab 's|"20 mm"|"60 mm"|'
add_block test-looks brick Brick ''
add_block test-other tile Tile 's|\[0.8, 0.2, 0.2\]|[0.8, 0.8, 0.2]|'
tag_and_fetch test-looks
tag_and_fetch test-other
design=$work/placed-appearance.mitcad
"$cli" run "$here/ui-scripts/placed-appearance.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_LOG_BODY_LOOKS=1
ui_start_display

run_phase() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2"
}

run_phase placed-appearance 'three components in their own colours while placed, after OK and after another material'
run_phase placed-appearance-reopened 'the same colours in the design opened again'
ui_finish "UI a placed component's appearance"
