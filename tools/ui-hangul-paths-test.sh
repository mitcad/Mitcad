#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/view/AnnotationDialogs.cpp
# check-all sources: core/model-drawing/src/pdf.rs core/model-drawing/src/svg.rs core/model-drawing/src/dxf.rs tools/cli
# check-all sources: tools/ui-scripts/hangul-paths.mitcad-ui tools/ui-scripts/hangul-paths.json
# check-all sources: tools/ui-scripts/hangul-paths-check.json
# A design whose folder and file are named in Hangul opened, edited, saved,
# saved under another Hangul name, exported and opened again (mitcad#4011),
# on a private Xvfb display: the Linux twin of
# tools/ui-windows-hangul-paths-test.ps1, which runs the same steps in the
# Windows VM on its default, non-Korean system locale. mitcad-cli makes
# tools/ui-scripts/hangul-paths.json (a block, Drawing1 with a Hangul title
# and a note of Latin and Hangul) into "한글 폴더/브래킷 도면.mitcad";
# MitCad opens it from the command line and runs
# tools/ui-scripts/hangul-paths.mitcad-ui (it says what it does: the note
# and the title typed in Hangul, the drawing exported as PDF, SVG and DXF
# under a Hangul name typed in the file dialog, saved, saved as
# "브래킷 도면 사본.mitcad" in the Save As dialog, closed, the first file
# opened again by its path typed in the Open dialog, the typed texts kept).
# Then both saved files are read back by mitcad-cli
# (tools/ui-scripts/hangul-paths-check.json), the exports are checked for
# the Hangul texts (the PDF in its Korean font with no character lost to
# '?', the SVG as typed, the DXF as \U+ escapes), and no file or folder
# anywhere under the test's folder has a name in another encoding.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hangul-paths-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hangul-paths.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
files="$work/files"
export HP_FOLDER="$files/한글 폴더"
export HP_NAME='브래킷 도면.mitcad' HP_COPY='브래킷 도면 사본.mitcad' HP_EXPORT='브래킷 도면 내보내기'
design="$HP_FOLDER/$HP_NAME"
mkdir -p "$HP_FOLDER"
"$cli" run "$here/ui-scripts/hangul-paths.json" --save "$design" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "mitcad-cli could not make the design"
}
[ -f "$design" ] || ui_fail "mitcad-cli did not save the design in the Hangul folder"
echo "ok   the design saved in a folder and a file named in Hangul"

# The driver's pacing (mitcad#5990): a 10 ms tick and a 60 ms settle after an
# input, in place of the 100 ms tick and 250 ms settle this test had.
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_TEST_INPUT=$here/ui-scripts/hangul-paths.mitcad-ui
ui_start_display
if ui_layout_part docked; then
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=docked --open "$design"
  for _ in $(seq 1 3600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.05
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Hangul paths driver timed out'
  wait "$UI_RUNNER" || ui_fail "the Hangul paths driver failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' 'opened, edited, exported, saved, saved as and opened again by Hangul paths'

  for name in "$HP_NAME" "$HP_COPY" "$HP_EXPORT.pdf" "$HP_EXPORT.svg" "$HP_EXPORT.dxf"; do
    [ -s "$HP_FOLDER/$name" ] || ui_fail "the Hangul folder lacks $name"
  done
  # A name that went through another encoding (UTF-8 read as Latin-1, or a
  # replacement character) would show as letters of U+0080 to U+00FF.
  stray=$(find "$files" -mindepth 1 | LC_ALL=C.UTF-8 grep -P '[\x{80}-\x{FF}\x{FFFD}]')
  [ -z "$stray" ] || ui_fail "a name written in another encoding: $stray"
  echo "ok   the design, its copy and the three exports in the Hangul folder, under their Hangul names"

  for file in "$design" "$HP_FOLDER/$HP_COPY"; do
    "$cli" run "$here/ui-scripts/hangul-paths-check.json" --open "$file" > "$work/check.log" 2>&1 || {
      cat "$work/check.log" >&2
      ui_fail "$(basename "$file") does not have the title and the note typed"
    }
  done
  echo "ok   both saved files have the title and the note as typed"

  out=$(cat -v "$HP_FOLDER/$HP_EXPORT.pdf")
  # 볼트 and 확인 (the note), 조립 (the title) in UTF-16.
  for run in '<BCFCD2B8> Tj' '<D655C778> Tj' '<C870B9BD> Tj' '/Encoding /UniKS-UCS2-H'; do
    grep -qF -- "$run" <<< "$out" || ui_fail "the PDF lacks '$run'"
  done
  grep -qF -- '(?' <<< "$out" && ui_fail "the PDF wrote a character as '?'"
  echo "ok   the PDF writes the note's and the title's Hangul in its Korean font"
  for text in 'M12 볼트 체결 확인' '브래킷 조립 Bracket'; do
    grep -qF -- "$text" "$HP_FOLDER/$HP_EXPORT.svg" || ui_fail "the SVG lacks \"$text\""
  done
  echo "ok   the SVG keeps the note and the title as typed"
  for text in '\U+BCFC\U+D2B8' '\U+D655\U+C778'; do
    grep -qF -- "$text" "$HP_FOLDER/$HP_EXPORT.dxf" || ui_fail "the DXF lacks the note's Hangul ($text)"
  done
  echo "ok   the DXF keeps the note's Hangul"
fi

ui_finish 'UI Hangul paths test'
