#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of MitCad Cloud's app journey (mitcad#1957) for its
# reviewer: tools/ui-cloud-mitcad-test.sh run in light and dark at the
# window widths 1440 and 390 (the window keeps its own minimum width), each
# step's screenshot kept:
#   <dir>/<theme>-<width>/a1-sign-in.png      Sign In to MitCad Cloud
#   <dir>/<theme>-<width>/a2-open-*.png       Open from MitCad Cloud
#   <dir>/<theme>-<width>/a2-opened.png       the project opened
#   <dir>/<theme>-<width>/a4-saved.png        saved to MitCad Cloud
#   <dir>/<theme>-<width>/a4-offline.png      an offline save waiting
#   <dir>/<theme>-<width>/a5-someone-saved-first.png
#   <dir>/<theme>-<width>/a6-someone-editing.png, a6-finished-editing.png
#   <dir>/<theme>-<width>/a8-quota-full.png
#   <dir>/<theme>-<width>/a11-rights.png
# Usage: tools/ui-cloud-mitcad-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=${1:?usage: tools/ui-cloud-mitcad-look.sh <dir>}
mkdir -p "$out"
status=0
for theme in light dark; do
  for width in 1440 390; do
    mkdir -p "$out/$theme-$width"
    echo "--- $theme, $width px"
    MITCAD_TEST_COLOR_SCHEME=$theme UI_CLOUD_WIDTH=$width UI_CLOUD_SHOTS=$out/$theme-$width \
      bash "$here/ui-cloud-mitcad-test.sh" || status=1
  done
done
ls -R "$out"
exit $status
