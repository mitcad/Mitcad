#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-gridfinity-review-look.sh tools/ui-scripts/gridfinity-review-library.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-design.mitcad-ui tools/ui-scripts/gridfinity-review-thumbnail.mitcad-ui
# check-all sources: tools/libraries/gridfinity tools/libraries/script_designs.py tools/libraries/view_preview.py
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp app/framework/CheckRow.cpp
# The Gridfinity review's look pictures, taken by the checks (mitcad#5767):
# tools/ui-gridfinity-review-look.sh is a one-off look that no check runs,
# so the review's pictures were left to hand runs. This test runs it with
# the test's folder as its <dir> (MITCAD_UI_LOG_DIR/ui-gridfinity-review-
# pictures when check-all gives a log folder, else
# build/ui-gridfinity-review-pictures), so that every picture the look script
# names is taken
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
# The library the look builds is in the test's own temporary folder when it
# has one (TMPDIR), not with the pictures, which a node writes over the
# network (mitcad#7534); without one it is kept beside them for the next run.
#
# In the bundle checks (mitcad#5989, tests over 100 s): the narrow window
# of the Floating layout (of the Docked one in its -docked run), light and
# dark, without the loading tiles, about a quarter of the look's starts.
# Every variant and the tiles are tools/ui-gridfinity-review-pictures-all-
# test.sh's (REVIEW_ALL=1), in the twice-daily checks; the look's own
# variants list REVIEW_VARIANTS says which it takes.
#
# Runs headless on Xvfb (see ui-test-lib.sh, through the look script).
# Usage: tools/ui-gridfinity-review-pictures-test.sh
#
# The -docked run (tools/ui-gridfinity-review-pictures-docked-test.sh, in
# the twice-daily checks) is the Docked split's twin (mitcad#5991), kept as
# it is by tools/ui-docked-split.py (OWN_TWIN): this script chooses its
# Docked work by the run's name. A run under another name (UI_PASS_SUFFIX)
# keeps a folder of its own: two runs side by side emptied each other's list
# of the dialogs' titles.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-gridfinity-review-pictures${UI_PASS_SUFFIX-}
else
  pictures=$root/build/ui-gridfinity-review-pictures${UI_PASS_SUFFIX-}
fi
# The variants this run takes: every one in the -all run (in a folder of
# its own, beside this one's in the same check), else the narrow window's
# light and dark of one layout.
if [ "${REVIEW_ALL:-0}" = 1 ]; then
  pictures=$pictures-all
  export REVIEW_VARIANTS=""
else
  case ${UI_PASS_SUFFIX-} in
  *docked*) bundle_layout=docked ;;
  *) bundle_layout=floating ;;
  esac
  export REVIEW_VARIANTS="$bundle_layout-narrow-light $bundle_layout-narrow-dark"
fi
# taken VARIANT: whether this run takes the variant.
taken() { [ -z "$REVIEW_VARIANTS" ] || [[ " $REVIEW_VARIANTS " == *" $1 "* ]]; }
mkdir -p "$pictures/logs"
started=$pictures/started.stamp
touch "$started"

fail() {
  echo "FAIL $*" >&2
  exit 1
}

if [ -n "${TMPDIR:-}" ]; then
  GRIDFINITY_REVIEW_WORK=$(mktemp -d "$TMPDIR/ui-gridfinity-review.XXXXXX") || exit 2
  export GRIDFINITY_REVIEW_WORK
  trap 'rm -rf -- "${GRIDFINITY_REVIEW_WORK:?}"' EXIT
fi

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
      taken "$variant" || continue
      picture=$pictures/placing-card-$variant.png
      [ -s "$picture" ] || fail "no picture placing-card-$variant.png"
      [ "$picture" -nt "$started" ] || fail "placing-card-$variant.png is an earlier run's, not this one's"
      grep -q '^Panel Place Component selecting at shows the accent fill: Selecting' "$pictures/library-$variant.log" ||
        fail "$variant: Place On did not take the picks with the accent fill and Selecting… (library-$variant.log)"
      echo "ok   $picture: Place On takes the picks"
    done
    taken "$layout-$width-light" && taken "$layout-$width-dark" || continue
    cmp -s "$pictures/placing-card-$layout-$width-light.png" "$pictures/placing-card-$layout-$width-dark.png" &&
      fail "placing-card-$layout-$width-dark.png is the light picture"
  done
done
echo "PASS the Gridfinity review's look pictures in $pictures"
