#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-gridfinity-review-look.sh
# check-all sources: tools/ui-scripts/gridfinity-review-library.mitcad-ui tools/ui-scripts/gridfinity-review-design.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-thumbnail.mitcad-ui tools/ui-scripts/gridfinity-review-tiles.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-lidded.mitcad-ui tools/ui-scripts/gridfinity-review-lidded.json
# check-all sources: tools/ui-scripts/gridfinity-review-lidded-colors.json
# check-all sources: tools/libraries/gridfinity tools/libraries/script_designs.py tools/libraries/view_preview.py
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp app/framework/CheckRow.cpp
# Every picture of the Gridfinity review's look (mitcad#5767): the Floating
# and the Docked layout, narrow and wide, light and dark, the loading
# tiles, and the lidded bin's hinge and latch (mitcad#7933).
# tools/ui-gridfinity-review-look.sh takes them, with this test's folder
# as its <dir> (<log folder>/ui-gridfinity-review-pictures-all, or
# build/ui-gridfinity-review-pictures-all). The library it builds is in a
# temporary folder of the run's own, not with the pictures, which a node
# writes over the network (GRIDFINITY_REVIEW_WORK, mitcad#7534), and is made
# anew each time, so that the pictures show today's program's. Checked: this
# run took Place Component's card
# while Place On takes the picks in each of the eight variants
# (placing-card-<variant>.png newer than the run's start, the look's log of
# the variant naming Place On with the accent fill and Selecting…,
# mitcad#5732), and the light and the dark picture of each layout and width
# differ. A test of the twice-daily category (tools/test-categories.tsv):
# the look starts MitCad some 18 times.
#
# Runs headless on Xvfb (see ui-test-lib.sh, through the look script).
# Usage: tools/ui-gridfinity-review-pictures-all-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-gridfinity-review-pictures-all
else
  # Work folder in the build tree, read after the run: a look review takes the
  # pictures from there.
  pictures=$root/build/ui-gridfinity-review-pictures-all
fi
mkdir -p "$pictures/logs"
started=$pictures/started.stamp
touch "$started"

fail() {
  echo "FAIL $*" >&2
  exit 1
}

GRIDFINITY_REVIEW_WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-gridfinity-review.XXXXXX") || exit 2
export GRIDFINITY_REVIEW_WORK
trap 'rm -rf -- "${GRIDFINITY_REVIEW_WORK:?}"' EXIT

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
