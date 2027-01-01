#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/library/MyPartNumbers.cpp app/library/MyPartNumbers.hpp app/library/PartOptions.cpp
# check-all sources: app/library/SupplierPreferences.cpp app/library/SupplierShops.cpp app/library/SupplierPartsDialog.cpp
# check-all sources: app/build/BuildLists.cpp app/files/LibraryDialogs.cpp core/model/src/part_numbers.rs
# check-all sources: core/vcs/src/library/numbers.rs core/vcs/src/library/api.rs core/model/src/document/library_parts.rs
# check-all sources: tools/ui-scripts/my-part-numbers.mitcad-ui tools/cli tools/libraries
# check-all sources: core/model/src/document/modified_parts.rs app/build/ListTables.cpp app/build/ListPages.cpp
# My Part Numbers (mitcad#6168) through the real UI, by the steps of
# tools/ui-scripts/my-part-numbers.mitcad-ui, with a small library of
# screws made by the generator, a design with one of them and the test's own
# user library folder (MITCAD_PRINT_LIBRARY_DIR): Preferences > Suppliers'
# group imports a CSV file with two sizes of a supplier no library knows
# and one unknown size, the same file again changes nothing, the export,
# the supplier's shop checked, Insert from Library's Supplier filter with
# its two sizes, the number in the Bill of Materials, and Remove. Then the
# commands of GitHub #2177: a library screw with a changed head height has a
# row of its own in the Bill of Materials, its CSV, text and PDF (read with
# pdftotext), named as modified and without the standard one's articles.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-my-part-numbers-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v pdftotext > /dev/null ||
  ui_fail "pdftotext (apt-get install poppler-utils) is needed to read the PDF's text"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-my-part-numbers.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache MITCAD_PRINT_LIBRARY_DIR=$work/print-library
lib=$work/fasteners

python3 "$root/tools/libraries/make-fastener-library.py" --cli "$cli" --out "$lib" --sizes M5,M6 \
  --standards iso4762,iso4017 --version 1.0.0 --commit > "$work/library.log" 2>&1 ||
  { cat "$work/library.log"; ui_fail 'the library generator'; }
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'
cat > "$work/design.json" << EOF
[{"cmd": "insert_component", "library": {"id": "mitcad-parts", "url": "$lib", "rev": "v1.0.0",
  "component": "iso4762", "config": "M6x20"}}]
EOF
"$cli" run "$work/design.json" --save "$work/my-part-numbers.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
cat > "$work/numbers.csv" << 'EOF'
Component;Supplier;Part Number;Pieces in Pack;Product Page
ISO 4762 M5x16;Screw Shop;0061 5 16;200;
DIN 912 M6x20;Screw Shop;0061 6 20;;https://shop.example/0061-6-20
ISO 4762 M6x21;Screw Shop;0061 6 21;;
EOF

export MITCAD_TEST_WORK=$work MITCAD_TEST_LIBRARY=$lib
export MITCAD_TEST_INPUT=$here/ui-scripts/my-part-numbers.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/my-part-numbers.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the My Part Numbers driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the My Part Numbers driver failed'; exit 1; }
ui_expect_log 'My Part Numbers imported: 2 new, 0 changed' 'two sizes of a supplier no library knows imported'
ui_expect_log 'My Part Numbers import read: 0 new, 0 changed, 2 the same, 1 not matched' \
  'the same file again changes nothing'
ui_expect_log 'Placing options filters start: Standard All, Supplier Screw Shop: 2 of ' 'the Supplier filter leaves its sizes'
ui_expect_log 'Build BOM row: 1 x ISO 4762 M6x20' 'the bill of materials lists the screw'
ui_expect_log 'My Part Numbers removed: Screw Shop, 2' 'the supplier removed after the question'
ui_expect_log 'TestDriver: done' 'every step of My Part Numbers passed'
for line in 'Designation,Supplier,Part Number,Material,Pieces in Pack,Product Page' \
  'ISO 4762 M5x16,Screw Shop,0061 5 16,,200,' \
  'DIN 912 M6x20,Screw Shop,0061 6 20,,,https://shop.example/0061-6-20'; do
  grep -Fxq -- "$line" < <(tr -d '\r' < "$work/exported.csv") ||
    { cat "$work/exported.csv"; ui_fail "the exported list lacks '$line'"; }
done
echo 'ok   the exported list has both numbers as they were written'
# The PDF's rows of the changed screw and of the standard one, each on a line.
pdf=$(pdftotext -enc UTF-8 -layout "$work/changed.pdf" -) || ui_fail 'the PDF of the Bill of Materials cannot be read'
# The font may draw the "fi" of "modified" as one glyph, which pdftotext gives as U+FB01.
pdf=${pdf//$'\xef\xac\x81'/fi}
changed=$(grep -E '^ *1 +modified from ISO 4017 M5x20' <<< "$pdf")
if [ -z "$changed" ] || grep -q 'Würth\|0057' <<< "$changed" ||
  ! grep -Eq '^ *1 +ISO 4017 M5x20 .*0057 +5 +20' <<< "$pdf"; then
  printf '%s\n' "$pdf" >&2
  ui_fail 'the PDF does not list the changed screw apart, as modified and without the articles'
fi
echo 'ok   the PDF lists the changed screw apart, as modified and without the articles'
ui_finish 'UI My Part Numbers'
