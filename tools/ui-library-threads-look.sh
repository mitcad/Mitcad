#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Look pictures of Modeled Threads (mitcad#7715) for their reviewer: a
# one-off visual check, not a recurring test (its name is not ui-*-test.sh,
# so no check picks it up). It runs
# tools/ui-scripts/library-threads-look.mitcad-ui in the Floating and the
# Docked layout, each on the light and the dark theme, with a stud whose
# thread is modeled in its size M10 and stays cosmetic in M8:
#   <dir>/<layout>-<theme>/threads-1-off.png             Modeled Threads off
#   <dir>/<layout>-<theme>/threads-2-preview-grooves.png on, before placing
#   <dir>/<layout>-<theme>/threads-3-stays-cosmetic.png  M8, the words
#   <dir>/<layout>-<theme>/threads-4-placed.png          the notice after
#   <dir>/<layout>-<theme>/threads-5-edit-options.png    Edit Options
#   <dir>/<layout>-<theme>/threads-6-library-window.png  the library window
#   <dir>/<layout>-<theme>/threads-7-replace.png         Replace Component
# and each run's log as look.log beside them.
#
# What to look for: the grooves of the thread on the preview in 2 and none
# in 1 and 3; in 3, 5 and 6 the warning with its icon right under the check
# box, whole, wrapped inside the panel, readable on both themes and said
# once; in 4 the same words in the message at the view's edge after what was
# placed; in 7 the warning among the details.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-threads-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-library-threads-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE GTK_THEME MITCAD_TEST_COLOR_SCHEME MITCAD_TEST_SYSTEM_TEXT_SIZE
export MITCAD_LIBRARIES_DIR=$DIR/cache
bash "$here/ui-scripts/library-threads-library.sh" "$cli" "$DIR" || { ui_fail 'the libraries'; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/library-threads-look.mitcad-ui

ui_start_display
for look in floating-light floating-dark docked-light docked-dark; do
  layout=${look%-*}
  theme=${look#*-}
  echo "--- $look"
  export MITCAD_TEST_WORK=$DIR/$look
  mkdir -p "$MITCAD_TEST_WORK" "$UI_CONFIG/Mitcad"
  # The Theme preference, written over the settings before each start.
  printf '[appearance]\ntheme=%s\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$DIR/library-threads.mitcad" "--chrome=$layout"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the look driver timed out ($look)"; exit 1; }
  wait "$UI_RUNNER" || { cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"; cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"
done
ls "$DIR"/*-*/threads-*.png
ui_finish "Modeled Threads, pictures in $DIR"
