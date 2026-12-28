#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Look pictures of Living Hinge (mitcad#7214): a one-off visual check, not a
# recurring test (its name is not ui-*-test.sh, so no check picks it up). It
# runs the input script of tools/ui-living-hinge-test.sh in the Floating and
# the Docked layout, each on the light and the dark theme, and keeps the
# pictures that script takes of the main window:
#   <dir>/<layout>-<theme>/living-hinge-preview.png  the panel, the slits
#       previewed in the plate and the message with their count
#   <dir>/<layout>-<theme>/living-hinge-plate.png    the finished plate
# and each run's log as <dir>/<layout>-<theme>/look.log.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-living-hinge-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-living-hinge-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_INPUT=$here/ui-scripts/living-hinge.mitcad-ui

UI_SCREEN_HEIGHT=1250
ui_start_display
for layout in floating docked; do
  for theme in light dark; do
    echo "--- The $layout layout, the $theme theme"
    export MITCAD_TEST_WORK=$DIR/$layout-$theme
    mkdir -p "$MITCAD_TEST_WORK"
    ui_clear_design_locks "$MITCAD_TEST_WORK"
    "$cli" run "$here/ui-scripts/living-hinge.json" --save "$MITCAD_TEST_WORK/living-hinge.mitcad" \
      > "$MITCAD_TEST_WORK/cli.log" 2>&1 || { cat "$MITCAD_TEST_WORK/cli.log"; ui_fail 'mitcad-cli: the plate'; exit 1; }
    # The Theme preference, written over the settings before each start.
    mkdir -p "$UI_CONFIG/Mitcad"
    printf '[appearance]\ntheme=%s\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
    ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$MITCAD_TEST_WORK/living-hinge.mitcad"
    for _ in $(seq 1 900); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the look driver timed out ($layout, $theme)"; exit 1; }
    wait "$UI_RUNNER" || { cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"; cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"
    ui_expect_log "Theme: $theme (preference" "the $theme theme"
    for shot in preview plate; do
      [ -s "$MITCAD_TEST_WORK/living-hinge-$shot.png" ] || ui_fail "no picture $layout-$theme/living-hinge-$shot.png"
      echo "ok   $MITCAD_TEST_WORK/living-hinge-$shot.png"
    done
  done
done

ui_finish "Living Hinge look pictures in $DIR"
