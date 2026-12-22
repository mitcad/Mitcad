#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-gridfinity-review-look.sh tools/ui-scripts/gridfinity-review-library.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-design.mitcad-ui tools/ui-scripts/gridfinity-review-thumbnail.mitcad-ui
# check-all sources: tools/libraries/gridfinity tools/libraries/script_designs.py tools/libraries/view_preview.py
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# The Gridfinity review's look pictures, taken by the checks (mitcad#5767):
# tools/ui-gridfinity-review-look.sh is a one-off look that no check runs,
# so the review's pictures were left to hand runs. This test runs it with
# the test's folder as its <dir> (MITCAD_UI_LOG_DIR/ui-gridfinity-review-
# pictures when check-all gives a log folder, else
# build/ui-gridfinity-review-pictures; the library it builds is kept there
# for the next run), so that every picture the look script names is taken
# (<window>-<layout>-<width>-<theme>.png, in the Floating and the Docked
# layout, narrow and wide, light and dark), and checks that this run took
# Place Component's card while Place On takes the picks in each of the
# eight variants: placing-card-<variant>.png newer than the run's start,
# and the look's log of the variant naming Place On with the accent fill
# and Selecting… (mitcad#5732, which the look's input script waits for
# before the picture). The light and the dark picture of each layout and
# width differ. A look review takes the pictures from there (look-reviews/
# in the test files) and judges them against docs/ui-conventions.md.
#
# Runs headless on Xvfb (see ui-test-lib.sh, through the look script).
# Usage: tools/ui-gridfinity-review-pictures-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-gridfinity-review-pictures
else
  pictures=$root/build/ui-gridfinity-review-pictures
fi
mkdir -p "$pictures/logs"
started=$pictures/started.stamp
touch "$started"

fail() {
  echo "FAIL $*" >&2
  exit 1
}

# The look's own failure pictures and kept logs apart from the pictures.
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  MITCAD_UI_LOG_DIR=$pictures/logs bash "$here/ui-gridfinity-review-look.sh" "$pictures" ||
    fail "tools/ui-gridfinity-review-look.sh (its logs in $pictures and $pictures/logs)"
else
  bash "$here/ui-gridfinity-review-look.sh" "$pictures" || fail "tools/ui-gridfinity-review-look.sh"
fi

for layout in floating docked; do
  for width in narrow wide; do
    for theme in light dark; do
      variant=$layout-$width-$theme
      picture=$pictures/placing-card-$variant.png
      [ -s "$picture" ] || fail "no picture placing-card-$variant.png"
      [ "$picture" -nt "$started" ] || fail "placing-card-$variant.png is an earlier run's, not this one's"
      grep -q '^Panel Place Component selecting at shows the accent fill: Selecting' "$pictures/library-$variant.log" ||
        fail "$variant: Place On did not take the picks with the accent fill and Selecting… (library-$variant.log)"
      echo "ok   $picture: Place On takes the picks"
    done
    cmp -s "$pictures/placing-card-$layout-$width-light.png" "$pictures/placing-card-$layout-$width-dark.png" &&
      fail "placing-card-$layout-$width-dark.png is the light picture"
  done
done
echo "PASS the Gridfinity review's look pictures in $pictures"
