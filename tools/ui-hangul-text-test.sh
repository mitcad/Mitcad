#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Language.cpp app/translations/mitcad_ko.ts app/view/AnnotationDialogs.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/view/ShortcutOverview.cpp
# check-all sources: app/view/ViewController.cpp app/framework/ShortcutDialog.cpp app/commands/SketchCommands.cpp
# check-all sources: app/view/MeasurementOverlay.cpp app/framework/TestDriver.cpp app/framework/UiSizes.cpp
# check-all sources: core/model-drawing/src/pdf.rs core/model-drawing/src/sheet.rs core/model-drawing/src/svg.rs
# check-all sources: core/sketch geometry/src/text.cpp tools/cli
# check-all sources: tools/ui-scripts/hangul-text.mitcad-ui tools/ui-scripts/hangul-text.json
# check-all sources: tools/ui-scripts/hangul-reopen.mitcad-ui
# check-all sources: app/printing
# Hangul typed, shown, kept, printed and exported through the Korean
# interface (mitcad#4011, mitcad#4078), on a private Xvfb display: mitcad-cli makes
# tools/ui-scripts/hangul-text.json into a folder and a file named in Hangul
# (a block, a sketch text of Latin and Hangul in the bundled Droid Sans,
# which has no Hangul, a 3D note named in Hangul, a drawing with a two-line
# note, a Hangul title block and a revision table); MitCad started with
# --language ko opens it and runs tools/ui-scripts/hangul-text.mitcad-ui
# (it says what it does: Box's panel, the Keyboard and Mouse Overview and
# Keyboard Shortcuts laid out whole in Korean; the drawing's note, title and
# author, the 3D note and the sketch text shown as kept and typed anew in
# mixed Latin and Hangul; revision A's description edited in its dialog,
# opened from its row in the Drawing panel; the sheet printed through
# File › Print to a PDF in the Hangul folder; saved), then a second start
# (mitcad#5990: it only reopens what the first typed, without typing, saving
# or exporting again):
#   1. Docked, a 1024 x 700 window, Text size 100 %, the system's font;
#   2. Floating, a 1440 x 900 window, Text size 150 %, the application font
#      DejaVu Sans, which has no Hangul (Qt's font fallback draws it), on
#      the design the first run saved, with tools/ui-scripts/hangul-reopen.mitcad-ui:
#      what the first run typed is shown when reopened (the drawing, the 3D
#      note and the sketch text), each dialog and panel laid out whole at
#      this size, the sheet printed with this font. The keyboard dialogs'
#      texts do not depend on the design or the font and are laid out once.
# These two starts are the test's Docked run, ui-hangul-text-docked
# (mitcad#5991); the test's own run is one start of the first run's steps
# (hangul-text.mitcad-ui) in the second run's layout, size and font,
# typing texts of its own, its saved design read back as the first run's.
# After each run the printed page's text is read with pdftotext: the note,
# the title block and the revision as typed, so each Hangul character was
# drawn with a glyph of a font that has it (a '?' or an empty box reads
# back as another character); the second run prints with the interface
# font DejaVu Sans, which has no Hangul. The saved file of the first run is
# read back by mitcad-cli (the texts as typed, the sketch text laid out in
# one line, which it is only when every character has a glyph), and the
# drawing is exported: the PDF writes the Hangul runs in its Korean font (no
# character lost to '?'; the edited revision's word too), the SVG (what
# File › Print draws) keeps the texts as they are, the DXF as \U+ escapes.
# No dialog's text cut and no command panel's input clipped at either size.
#
# Needs a font with Hangul (fonts-noto-cjk on Debian and Ubuntu) for the
# sketch text's fallback glyphs and the interface's; skipped (exit 0, a
# "skipped:" line) where fontconfig lists none. Needs pdftotext
# (poppler-utils, tools/dev-env/install-packages.sh) for the printed page.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hangul-text-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)

if command -v fc-list > /dev/null && [ -z "$(fc-list :lang=ko family)" ]; then
  echo "skipped: no font with Hangul (apt-get install fonts-noto-cjk); Hangul cannot be drawn"
  exit 0
fi

. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v jq > /dev/null || ui_fail "jq is needed to write the checks of the saved design"
command -v pdftotext > /dev/null ||
  ui_fail "pdftotext (apt-get install poppler-utils) is needed to read the printed page's text"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hangul-text.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The driver's pacing (mitcad#5990): a 10 ms tick and a 60 ms settle after an
# input, in place of the 100 ms tick and 250 ms settle this test had.
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
folder="$work/한글 폴더"
file="$folder/브래킷 도면.mitcad"
mkdir -p "$folder"
"$cli" run "$here/ui-scripts/hangul-text.json" --save "$file" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "mitcad-cli could not make the design (a Hangul sketch text without glyphs is refused)"
}
[ -f "$file" ] || ui_fail "mitcad-cli did not save $file"
echo "ok   the design saved in a folder and a file named in Hangul"

# The text with no white space: pdftotext puts its own spaces between the
# runs of the page (a Latin and a Hangul run are drawn in two fonts), and
# a table's row reads as one line.
squeezed() { tr -d '[:space:]' <<< "$1"; }

# check_printed name: the printed page carries the texts the run typed.
check_printed() {
  local name=$1 out text
  [ "$(head -c 5 "$HT_PRINTED")" = "%PDF-" ] || ui_fail "$name: File › Print wrote no PDF"
  [ "$(grep -aoE '/Type */Page([^s]|$)' "$HT_PRINTED" | wc -l | tr -d ' ')" = 1 ] ||
    ui_fail "$name: the printed PDF has not one page"
  pdftotext -enc UTF-8 "$HT_PRINTED" "$work/printed-$name.txt" 2> "$work/printed-$name.log" || {
    cat "$work/printed-$name.log" >&2
    ui_fail "$name: pdftotext cannot read the printed page"
  }
  out=$(squeezed "$(cat "$work/printed-$name.txt")")
  for text in "$HT_NOTE1" "$HT_NOTE2" "$HT_TITLE" "$HT_AUTHOR" "$HT_REVISION"; do
    grep -qF -- "$(squeezed "$text")" <<< "$out" ||
      ui_fail "$name: the printed page lacks \"$text\" (its text: $(head -c 600 "$work/printed-$name.txt" | tr '\n' ' '))"
  done
  echo "ok   $name: the printed page carries the notes, the title block and the edited revision in Hangul"
}

# check_saved name: the saved design read back has the texts, and its
# drawing exports them readable (the first run only: the second saves nothing).
check_saved() {
  local name=$1 out text run

  jq -n --arg title "$HT_TITLE" --arg author "$HT_AUTHOR" --arg note "$HT_NOTE1"$'\n'"$HT_NOTE2" \
    --arg note3d "$HT_3D" --arg sketch "$HT_SKETCH" --arg revision "$HT_REVISION" '[
    {"comment": "SPDX-License-Identifier: MIT"},
    {"expect": {"feature": "F3", "status": "ok"}},
    {"expect": {"query": {"query": "sketch", "uid": "F3"}, "result": {"texts": [{"text": $sketch, "lines": 1}]}}},
    {"expect": {"query": {"query": "annotations"}, "some": {"name": "체결 메모", "kind": "note", "label": {"text": $note3d}}}},
    {"expect": {"query": {"query": "drawing", "drawing": "D1", "geometry": false}, "result": {
      "sheets": [{"title_block": {"title": $title, "author": $author}, "annotations": [{"text": $note}]}],
      "revisions": [{"letter": "A", "description": $revision}]}}}
  ]' > "$work/check-$name.json" || ui_fail "$name: cannot write the checks"
  "$cli" run "$work/check-$name.json" --open "$file" > "$work/check-$name.log" 2>&1 || {
    cat "$work/check-$name.log" >&2
    ui_fail "$name: the saved design does not have the texts typed"
  }
  echo "ok   $name: the saved design has the title, author, notes, revision and sketch text as typed"

  "$cli" export-drawing "$file" "$work/$name.pdf" --drawing D1 > "$work/pdf-$name.log" 2>&1 || {
    cat "$work/pdf-$name.log" >&2
    ui_fail "$name: the drawing was not exported as PDF"
  }
  out=$(cat -v "$work/$name.pdf")
  # 볼트 (the note), 브래킷 (the title), 최초 (the revision) in UTF-16, and
  # the word the run typed into the revision (HT_REVISION_RUN).
  for run in '<BCFCD2B8> Tj' '<BE0CB798D0B7> Tj' '<CD5CCD08> Tj' "$HT_REVISION_RUN" '/Encoding /UniKS-UCS2-H'; do
    grep -qF -- "$run" <<< "$out" || ui_fail "$name: the PDF lacks '$run'"
  done
  grep -qF -- '(?' <<< "$out" && ui_fail "$name: the PDF wrote a character as '?'"
  echo "ok   $name: the PDF writes the note's, the title's and the edited revision's Hangul in its Korean font"

  "$cli" export-drawing "$file" "$work/$name.svg" --drawing D1 > "$work/svg-$name.log" 2>&1 || {
    cat "$work/svg-$name.log" >&2
    ui_fail "$name: the drawing was not exported as SVG"
  }
  out=$(cat "$work/$name.svg")
  for text in "$HT_NOTE1" "$HT_NOTE2" "$HT_TITLE" "$HT_AUTHOR" "$HT_REVISION"; do
    grep -qF -- "$text" <<< "$out" || ui_fail "$name: the SVG lacks \"$text\""
  done
  grep -qF -- "$HT_REVISION_SHOWN" <<< "$out" && ui_fail "$name: the SVG still has the revision as it was"
  echo "ok   $name: the SVG keeps the notes, the title block and the edited revision as typed"

  "$cli" export-drawing "$file" "$work/$name.dxf" --drawing D1 > "$work/dxf-$name.log" 2>&1 || {
    cat "$work/dxf-$name.log" >&2
    ui_fail "$name: the drawing was not exported as DXF"
  }
  grep -qF -- '\U+BCFC\U+D2B8' "$work/$name.dxf" || ui_fail "$name: the DXF lacks the note's Hangul"
  echo "ok   $name: the DXF keeps the note's Hangul"
}

# run name layout width height text font script: one start of MitCad in Korean
# on the design with those settings, running tools/ui-scripts/<script>.mitcad-ui;
# the app ends with the script's steps.
run() {
  local name=$1 layout=$2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$7.mitcad-ui
  export HT_WIDTH=$3 HT_HEIGHT=$4
  # File › Print prints to this PDF, named in Hangul, in place of the
  # system's print dialog (app/printing/PaperPrint.cpp).
  export HT_PRINTED="$folder/인쇄 도면 $name.pdf"
  export MITCAD_TEST_PRINT_PDF=$HT_PRINTED
  mkdir -p "$(dirname "$conf")"
  {
    printf '[appearance]\ntextSize=%s\n' "$5"
    [ "$6" = system ] || printf 'fontFamily=%s\n' "$6"
  } > "$conf"
  echo "--- $name: $layout, ${3} x ${4}, Text size $5%, font $6"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout" --language=ko --open "$file"
  for _ in $(seq 1 7200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.05
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the Hangul text driver timed out"
  wait "$UI_RUNNER" || ui_fail "$name: the Hangul text driver failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: Hangul typed into the notes, the title block, the revision and the sketch text, printed, saved"
  grep -E '^TestDriver: texts whole: |^Interface size layout: |^Application font: ' "$UI_LOG" | sed 's/^/     /'
  if grep -E '^Panel .+ inputs clipped: ' "$UI_LOG" | LC_ALL=C sort -u | sed 's/^/     /' | grep .; then
    ui_fail "$name: an input of a command panel is clipped"
  fi
  echo "ok   $name: no input of a command panel clipped"
  check_printed "$name"
}

ui_start_display

export HT_TITLE_SHOWN='브래킷 Bracket' HT_TITLE='브래킷 조립 Bracket' HT_AUTHOR='김하늘 Kim'
export HT_NOTE1='M12 볼트 체결' HT_NOTE2='Bolt 4개 와셔'
export HT_3D_SHOWN='체결 토크 Torque 10' HT_3D='체결 토크 Torque 25 N·m'
export HT_SKETCH_SHOWN='M10 볼트 Bolt' HT_SKETCH='M12 볼트 Bolt'
# 수정 in UTF-16, as the exported PDF writes it.
export HT_REVISION_SHOWN='최초 발행 Initial release' HT_REVISION='최초 발행 수정 Revised' HT_REVISION_RUN='<C218C815> Tj'
if ui_layout_part docked; then
  run docked docked 1024 700 100 system hangul-text
  check_saved docked

  # The second run types nothing: it shows what the first typed.
  export HT_TITLE_SHOWN=$HT_TITLE HT_3D_SHOWN=$HT_3D HT_SKETCH_SHOWN=$HT_SKETCH HT_REVISION_SHOWN=$HT_REVISION
  run floating floating 1440 900 150 'DejaVu Sans' hangul-reopen
else
  # The test's own run (ui-hangul-text, mitcad#5991; its Docked run is
  # ui-hangul-text-docked): one start, Floating at this size and font,
  # which types its own texts over the design's and saves them.
  export HT_TITLE='브래킷 조립품 Bracket assembly' HT_AUTHOR='이서연 Lee'
  export HT_NOTE1='M16 볼트 체결 (KS B 1002)' HT_NOTE2='Bolt 6개 와셔 포함'
  export HT_3D='와셔 포함 Washer 30 N·m'
  export HT_SKETCH='M16 볼트 Bolt'
  # 재발행 in UTF-16.
  export HT_REVISION='최초 발행 재발행 Reissued' HT_REVISION_RUN='<C7ACBC1CD589> Tj'
  run floating floating 1440 900 150 'DejaVu Sans' hangul-text
  check_saved floating
fi

ui_finish 'UI Hangul text test'
