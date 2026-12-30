#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/BuildLists.cpp app/build/CutListTables.cpp app/build/ListTables.cpp app/build/ListPages.cpp
# check-all sources: app/framework/TestDriver.cpp core/model-build/src/cut_list.rs core/model-api/src/build.rs
# check-all sources: tools/cli/tests/build_timber_stock.mitcad tools/cli tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/timber-cut-list.mitcad-ui tools/ui-scripts/timber-cut-list.json
# The Cut List of timber (mitcad#7302, GitHub #2028) through the real
# window, in the Floating and the Docked layout: the shared input script
# tools/ui-scripts/timber-cut-list.mitcad-ui (also run on Windows,
# app.ui-windows-timber-cut-list, and macOS, app.ui-macos-timber-cut-list)
# on a 48 x 98 member of 1200 mm from the standard stock lengths, the same
# from 5400 mm alone and a profile, which mitcad-cli places on the synthetic
# timber of tools/cli/tests/build_timber_stock.mitcad: the offcuts at a kerf
# of 3 and 6 mm, the headings Maximum Stock Length and Stock Lengths Used,
# and the same in the copied and saved CSV and text. Here also the saved and
# the printed PDF's text, read with pdftotext (poppler-utils,
# tools/dev-env/install-packages.sh): both the same, with whole headings.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timber-cut-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
root=$(cd "$here/.." && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v pdftotext > /dev/null ||
  ui_fail "pdftotext (apt-get install poppler-utils) is needed to read the PDF's text"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timber-cut-list.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
wood_fixture timber-cut-list "$work" "$cli" || { cat "$work/fixture.log"; ui_fail "mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/timber-cut-list.mitcad-ui
ui_start_display

# pdf_words FILE: a PDF's text, a word on each line.
pdf_words() { pdftotext -enc UTF-8 "$1" - | tr -s '[:space:]' '\n'; }

# cut_list NAME [app arguments]: the script's steps in one layout, its files
# in a folder of its own.
cut_list() {
  local name=$1 file words word
  shift
  echo "=== The cut list of timber, $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "${WOOD_ARGS[@]}" "$@"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the timber cut list driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the timber cut list driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the offcuts at 3 and 6 mm, the table, the CSV and the text agree"
  # The PDFs: the stock's headings whole (cut ones would end in "…"), the
  # offcuts and the lengths used at a kerf of 6 mm.
  for file in timber-cut-list.pdf timber-cut-list-printed.pdf; do
    words=$(pdf_words "$MITCAD_TEST_WORK/$file") || ui_fail "$name: $file cannot be read"
    for word in Maximum Used 'pieces)' 5400.0 2700.0 1494.0 4194.0 4994.0; do
      grep -qxF -- "$word" <<< "$words" || ui_fail "$name: $file lacks \"$word\": $(tr '\n' ' ' <<< "$words" | head -c 900)"
    done
    echo "ok   $name: $file has the headings, the lengths and the offcuts"
  done
  diff <(pdf_words "$MITCAD_TEST_WORK/timber-cut-list.pdf" | sort) \
    <(pdf_words "$MITCAD_TEST_WORK/timber-cut-list-printed.pdf" | sort) > /dev/null ||
    ui_fail "$name: the printed cut list differs from the saved PDF"
  echo "ok   $name: the print has the PDF's text"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  cut_list Floating --chrome=floating
fi
if ui_layout_part docked; then
  cut_list Docked --chrome=docked
fi
ui_finish 'UI timber cut list'
