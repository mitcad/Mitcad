#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of Insert from Library's Download and Insert and of Update's
# report (mitcad#6917) for their reviewer, not a recurring test: the tests
# tools/ui-community-library-test.sh, tools/ui-community-library-pictures-test.sh
# and tools/ui-subscriber-library-test.sh run in the light and the dark
# scheme, their pictures kept:
#   <dir>/<theme>/download.png             a Community component not here yet
#   <dir>/<theme>/insert.png               the same one after Download
#   <dir>/<theme>/update-report.png        a library updated
#   <dir>/<theme>/update-report-limit.png  the daily download limit used up
#   <dir>/<theme>/update-report-needs.png  one updated, one that needs a
#                                          subscription
#   <dir>/<theme>/official.png             components of MitCad's own
#                                          libraries and of another
#                                          (mitcad#7305)
#
# What to look for: the main button in one place and of one width with both
# texts, the default one; the details say Download; the reports' lines whole
# and readable on both schemes; in official.png MitCad under the Index pin's
# name and Community under the Hex bolt's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-download-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=${1:?usage: tools/ui-library-download-look.sh <dir>}
mkdir -p "$out"
out=$(cd "$out" && pwd)
# Qt's generic platform theme has no dark scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
status=0
for theme in light dark; do
  for test in community-library community-library-pictures subscriber-library; do
    echo "--- $test, $theme"
    MITCAD_TEST_COLOR_SCHEME=$theme UI_PICTURES=$out/$theme bash "$here/ui-$test-test.sh" || status=1
  done
done
ls -R "$out"
exit $status
