#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The setup sheet's printed pages (mitcad#7224), pictures for the visual
# check: a one-off look script, not a recurring test (its name is not
# ui-*-test.sh, so no check picks it up). It runs
# tools/ui-cam-setup-sheet-test.sh for the pages of an inch job and a
# metric one, prints each to PDF with a Chromium browser without a window
# and saves the PDF's pages as pictures:
#   <dir>/saved.html, .pdf, saved-1.png ...      the inch job, Setup Sheet…
#   <dir>/posted - setup sheet.html ...          the one beside the program
#   <dir>/unsaved.html ...                       the design with a change
#   <dir>/metric.html ...                        the metric job
# What to look at: on the inch job no millimetre but in the 6 mm tool's
# name, the dimensions in the tools' pictures too; the unit's line under
# the title; the title, the version and the program's code on one line
# without running into each other; the parts' table whole within the page;
# the version also at the foot of every sheet of paper; the metric job as
# before but for the unit's line and the version.
#
# The browser: MITCAD_PRINT_BROWSER, else chromium, chromium-browser,
# google-chrome or microsoft-edge. The build root has none: with --print
# the pages a run has kept in <dir> (UI_SHOTS) are printed where there is
# one, without starting MitCad.
#
# Runs headless on Xvfb (see ui-test-lib.sh); needs pdftoppm. <dir> keeps
# the browser's profile (print-profile) for the next run.
# Usage: tools/ui-cam-setup-sheet-look.sh [--print] <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
print_only=0
[ "${1:-}" = --print ] && { print_only=1; shift; }
dir=${1:?usage: tools/ui-cam-setup-sheet-look.sh [--print] <dir>}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
if [ "$print_only" = 0 ]; then
  UI_SHOTS=$dir "$here/ui-cam-setup-sheet-test.sh" || exit 1
fi
browser=${MITCAD_PRINT_BROWSER:-}
for name in chromium chromium-browser google-chrome microsoft-edge; do
  [ -n "$browser" ] || browser=$(command -v "$name" || true)
done
[ -n "$browser" ] || {
  echo "FAIL no Chromium browser to print with; the pages are in $dir: run this with --print where there is one" >&2
  exit 1
}
failed=0
for page in saved "posted - setup sheet" unsaved metric; do
  # An earlier run's print never passes for this one's.
  : > "$dir/$page.pdf"
  "$browser" --headless --disable-gpu --user-data-dir="$dir/print-profile" --no-pdf-header-footer \
    --print-to-pdf="$dir/$page.pdf" "file://${dir// /%20}/${page// /%20}.html" > "$dir/print.log" 2>&1
  if [ -s "$dir/$page.pdf" ] && pdftoppm -r 110 -png "$dir/$page.pdf" "$dir/$page"; then
    echo "ok   $dir/$page: $(find "$dir" -maxdepth 1 -name "$page-*.png" | wc -l) pages"
  else
    echo "FAIL $page not printed: $(tail -3 "$dir/print.log")" >&2
    failed=1
  fi
done
exit "$failed"
