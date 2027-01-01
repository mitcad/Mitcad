#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of the Gridfinity review's look (mitcad#5767) as UI tests, one
# for each layout and width (in one test the eight variants took 237 s
# in some 18 starts of MitCad; in parts check-all spreads them over its hosts):
# tools/ui-gridfinity-review-pictures-<layout>-<width>-test.sh, with <layout>
# floating or docked and <width> narrow or wide. Sourced by them.
#
#   ui_gridfinity_review_pictures LAYOUT WIDTH
#       tools/ui-gridfinity-review-look.sh takes every picture of the layout
#       and width, light and dark (REVIEW_VARIANTS), with the test's folder as
#       its <dir> (<log folder>/ui-gridfinity-review-pictures-<layout>-<width>,
#       or the same below build/); its own checks are the test's too. The
#       library it builds is in a temporary folder of the run's own, not with
#       the pictures, which a node writes over the network
#       (GRIDFINITY_REVIEW_WORK, mitcad#7534), and is made anew each time, so
#       that the pictures show today's program's. Checked besides: this run
#       took Place Component's card while Place On takes the picks in both
#       variants (placing-card-<variant>.png newer than the run's start, the
#       look's log of the variant naming Place On with the accent fill and
#       Selecting…, mitcad#5732), and the light and the dark picture differ,
#       which is why one test takes both.

ui_gridfinity_review_pictures() {
  local layout=$1 width=$2 name here root pictures started theme variant picture
  name=ui-gridfinity-review-pictures-$layout-$width
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  root=$(cd "$here/.." && pwd)
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    pictures=$MITCAD_UI_LOG_DIR/$name
  else
    # Work folder in the build tree, read after the run: a look review takes the
    # pictures from there.
    pictures=$root/build/$name
  fi
  mkdir -p "$pictures/logs"
  started=$pictures/started.stamp
  touch "$started"

  GRIDFINITY_REVIEW_WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-gridfinity-review.XXXXXX") || exit 2
  export GRIDFINITY_REVIEW_WORK
  trap 'rm -rf -- "${GRIDFINITY_REVIEW_WORK:?}"' EXIT

  export REVIEW_VARIANTS="$layout-$width-light $layout-$width-dark"
  # The look's own failure pictures and kept logs apart from the pictures.
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    MITCAD_UI_LOG_DIR=$pictures/logs bash "$here/ui-gridfinity-review-look.sh" "$pictures" ||
      ui_gridfinity_review_fail "tools/ui-gridfinity-review-look.sh (its logs in $pictures and $pictures/logs)"
  else
    bash "$here/ui-gridfinity-review-look.sh" "$pictures" ||
      ui_gridfinity_review_fail "tools/ui-gridfinity-review-look.sh"
  fi

  for theme in light dark; do
    variant=$layout-$width-$theme
    picture=$pictures/placing-card-$variant.png
    [ -s "$picture" ] || ui_gridfinity_review_fail "no picture placing-card-$variant.png"
    [ "$picture" -nt "$started" ] ||
      ui_gridfinity_review_fail "placing-card-$variant.png is an earlier run's, not this one's"
    grep -q '^Panel Place Component selecting at shows the accent fill: Selecting' "$pictures/library-$variant.log" ||
      ui_gridfinity_review_fail "$variant: Place On did not take the picks with the accent fill and Selecting… (library-$variant.log)"
    echo "ok   $picture: Place On takes the picks"
  done
  cmp -s "$pictures/placing-card-$layout-$width-light.png" "$pictures/placing-card-$layout-$width-dark.png" &&
    ui_gridfinity_review_fail "placing-card-$layout-$width-dark.png is the light picture"
  echo "PASS the Gridfinity review's look pictures, $layout and $width, in $pictures"
}

ui_gridfinity_review_fail() {
  echo "FAIL $*" >&2
  exit 1
}
