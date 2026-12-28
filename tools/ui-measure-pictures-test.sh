#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-measure-test.sh app/MainWindowMeasureHistory.cpp app/MainWindowMeasurements.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# Measure's look pictures, taken by the checks (mitcad#5767): the picture
# part of tools/ui-measure-test.sh runs only when that test gets a
# picture's path, which a check run never gives it, so its own checks
# (Selection 2 taking the picks with the accent fill and Selecting… in the
# Docked light, the Floating and the Docked dark run, the rows under the
# result as far apart with the History unfolded as folded) and its
# pictures were left to hand runs. This test runs that part alone
# (MITCAD_MEASURE_PICTURES_ONLY=1; the steps before it are
# tools/ui-measure-test.sh's own run's) with a path in the test's folder,
# <dir>/measure.png, so that it takes
#   measure.png               the two round faces, Docked, light
#   measure-history.png       the History unfolded, its first row shown
#                             again (selected) and the pointer on the
#                             second (hovered), light
#   measure-floating.png      the two top discs, Floating, light
#   measure-dark.png          the two round faces, Docked, dark
#   measure-dark-history.png  the History as in measure-history.png, dark
# and checks that each one was taken by this run (newer than its start),
# that the dark pictures are not the light ones and that the History's
# pictures are not the folded ones. <dir> is
# MITCAD_UI_LOG_DIR/ui-measure-pictures when check-all gives a log folder,
# else build/ui-measure-pictures; the inner run's own failure pictures and
# kept logs go to <dir>/logs, apart from tools/ui-measure-test.sh's own run.
# A look review takes the pictures from there (look-reviews/ in the test
# files) and judges the selected and the hovered History rows' bands
# (rounded and inset, mitcad#5668) and Selection 2 while it takes the picks
# (mitcad#5732) against docs/ui-conventions.md.
#
# Runs headless on Xvfb (see ui-test-lib.sh, through ui-measure-test.sh).
# Usage: tools/ui-measure-pictures-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-measure-pictures
else
  pictures=$root/build/ui-measure-pictures
fi
mkdir -p "$pictures/logs"
started=$pictures/started.stamp
touch "$started"

fail() {
  echo "FAIL $*" >&2
  exit 1
}

if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  MITCAD_MEASURE_PICTURES_ONLY=1 MITCAD_UI_LOG_DIR=$pictures/logs \
    bash "$here/ui-measure-test.sh" "$pictures/measure.png" ||
    fail "tools/ui-measure-test.sh with the pictures (its logs in $pictures/logs)"
else
  MITCAD_MEASURE_PICTURES_ONLY=1 bash "$here/ui-measure-test.sh" "$pictures/measure.png" ||
    fail "tools/ui-measure-test.sh with the pictures"
fi

for name in measure measure-history measure-floating measure-dark measure-dark-history; do
  picture=$pictures/$name.png
  [ -s "$picture" ] || fail "no picture $name.png"
  [ "$picture" -nt "$started" ] || fail "$name.png is an earlier run's, not this one's"
  echo "ok   $picture"
done
cmp -s "$pictures/measure.png" "$pictures/measure-dark.png" && fail "measure-dark.png is the light picture"
cmp -s "$pictures/measure-history.png" "$pictures/measure-dark-history.png" &&
  fail "measure-dark-history.png is the light History's picture"
cmp -s "$pictures/measure.png" "$pictures/measure-history.png" && fail "measure-history.png is the folded History's picture"
cmp -s "$pictures/measure-dark.png" "$pictures/measure-dark-history.png" &&
  fail "measure-dark-history.png is the folded History's picture"
echo "ok   the light and dark pictures differ, and the History's from the folded ones"
echo "PASS Measure's look pictures in $pictures"
