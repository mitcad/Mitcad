#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A texture's tint (mitcad#3712, mitcad#3759): a one-off visual check, not
# a recurring test (its name is not ui-*-test.sh, so no check picks it
# up). It runs tools/ui-texture-tint-test.sh (two equal boxes in Wood -
# Cherry; a copy of Cherry with a walnut Tint, #5c3d26, made in Edit
# Appearances and given to the right box) with more render samples, and
# keeps its pictures in <dir>:
#   <dir>/shaded-cherry.png    the shaded view, both boxes in Cherry
#   <dir>/tint-dialog.png      Edit Appearances with the copy selected: the
#                              Tint beside Base color, its swatch and
#                              preview tinted
#   <dir>/shaded-tinted.png    the shaded view, the right box tinted
#   <dir>/rendered-tinted.png  the rendered view, the right box tinted
# The test's output (its steps and the colours it measured) as
# <dir>/look.log.
#
# What to look for: the right box shows the same grain as the left one,
# darkened to a walnut brown (not grey, not black, not a flat colour);
# the left box keeps Cherry's colour; the shaded and rendered views agree
# on the right box's colour; the dialog's Tint row and swatch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-texture-tint-look.sh <dir> [render samples, default 128]

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
DIR=${1:?usage: tools/ui-texture-tint-look.sh <dir> [render samples]}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
UI_PICTURES=$DIR UI_RENDER_SAMPLES=${2:-128} bash "$here/ui-texture-tint-test.sh" 2>&1 | tee "$DIR/look.log"
status=${PIPESTATUS[0]}
echo "pictures in $DIR"
exit "$status"
