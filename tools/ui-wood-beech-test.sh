#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MaterialCommands.cpp app/print/MaterialsDialog.cpp app/print/PrintLibrary.cpp app/browser/LibraryPicker.cpp
# check-all sources: app/view/TexturedBody.hpp app/render/GrainProjection.hpp app/render/CyclesRenderer.cpp app/OcctViewer.cpp tools/cli
# check-all sources: core/model-base/src/appearance.rs core/model-base/src/appearance/wood_textures.rs core/model-base/textures
# check-all sources: core/model-leaves/src/material_dataset.rs core/model-leaves/data/wood_materials.json
# check-all sources: tools/ui-wood-beech.py
# Beech with its physical values and its own grain (mitcad#7578) through the
# real UI: the driver's script tools/ui-scripts/wood-beech.mitcad-ui on
# three boards that mitcad-cli makes (it says what it does: the dataset's
# beech given to a board by the Material tool, its look alone given to a
# steel board by the Appearance tool, whose grain is then laid along an
# edge, and the beech made in My library), then the saved design opened
# again (wood-beech-reopen.mitcad-ui). In the pictures of the shaded and the
# rendered view the first board's grain runs along x and the second's along
# y, and the board without the texture shows none (tools/ui-wood-beech.py).
# Texture sources on the internet stay off, as they are at first.
# The pictures stay in build/ui-wood-beech-pictures (UI_PICTURES).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wood-beech-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
root=$(cd "$here/.." && pwd)
cli=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-wood-beech.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_PICTURES=${UI_PICTURES:-$root/build/ui-wood-beech-pictures}
mkdir -p "$MITCAD_TEST_PICTURES"
export MITCAD_RENDER_SAMPLES=16
# The user's library in the test's own folder: no materials of the user's.
export MITCAD_PRINT_LIBRARY_DIR=$work/print-library
file=$work/beech.mitcad
"$cli" run "$here/ui-scripts/wood-beech.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run wood-beech.json failed"; exit 1; }

# run_script name: the app on the design with the driver's script, to its end.
run_script() {
  MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui \
    ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$file"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

ui_start_display
run_script wood-beech
ui_expect_log 'TestDriver: done' "the beech given as a material, as a look alone and made in My library"
for picture in shaded rendered; do
  python3 "$here/ui-wood-beech.py" "$UI_LOG" "$MITCAD_TEST_PICTURES/beech-$picture.png" ||
    { ui_fail "the $picture view does not show the beech's grain"; exit 1; }
done
run_script wood-beech-reopen
ui_expect_log 'TestDriver: done' "the saved design opened again with its beech and its grain"
ui_finish "Beech, its values and its grain (pictures in $MITCAD_TEST_PICTURES)"
