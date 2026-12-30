#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Look pictures of Mount Component on a flat face (mitcad#6892): a one-off
# visual check, not a recurring test (its name is not ui-*-test.sh, so no
# check picks it up). It runs the input script of
# tools/ui-build-mount-face-test.sh in the Floating and the Docked layout,
# each on the light and the dark theme, and keeps the pictures that script
# takes of the main window as <dir>/<layout>-<theme>/build-mount-face-*.png:
#   edges      on a face, measured from two edges, turned
#   refused    a mount hole past the edge
#   existing   on four threaded holes that are there
#   holes-in   on a plate placed twice, with Holes In
#   linked     on a linked plate, machined in the assembly
# and each run's log as <dir>/<layout>-<theme>/look.log.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-face-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-build-mount-face-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE GTK_THEME MITCAD_TEST_COLOR_SCHEME

"$cli" run "$here/ui-scripts/build-mount-face-base.json" --save "$DIR/base.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail 'mitcad-cli: the linked plate'; }
sed "s|BASE_FILE|$DIR/base.mitcad|g" "$here/ui-scripts/build-mount-face.json" > "$DIR/design.json"
"$cli" run "$DIR/design.json" --save "$DIR/build-mount-face.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-face.mitcad-ui
ui_start_display
for layout in floating docked; do
  for theme in light dark; do
    echo "--- The $layout layout, the $theme theme"
    export MITCAD_TEST_WORK=$DIR/$layout-$theme
    export MITCAD_TEST_LOOK_DIR=$MITCAD_TEST_WORK
    mkdir -p "$MITCAD_TEST_WORK"
    # The Theme preference, written over the settings before each start.
    mkdir -p "$UI_CONFIG/Mitcad"
    printf '[appearance]\ntheme=%s\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
    ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$DIR/build-mount-face.mitcad" --chrome=$layout
    for _ in $(seq 1 900); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the look driver timed out ($layout, $theme)"; exit 1; }
    wait "$UI_RUNNER" || { cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"; cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"
    for shot in edges refused existing holes-in linked; do
      [ -s "$MITCAD_TEST_WORK/build-mount-face-$shot.png" ] || ui_fail "no picture $layout-$theme/$shot"
      echo "ok   $MITCAD_TEST_WORK/build-mount-face-$shot.png"
    done
  done
done

ui_finish "Mount Component on a flat face: look pictures in $DIR"
