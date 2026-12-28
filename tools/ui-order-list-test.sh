#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/OrderList.cpp app/build/OrderListDialog.cpp app/build/BuildLists.cpp
# check-all sources: app/library/SupplierShops.cpp app/library/PartSuppliers.cpp core/model-leaves/src/order_list.rs
# check-all sources: core/model-commands/src/document/order_parts.rs core/model-leaves/src/supplier_shops.rs
# check-all sources: core/model/src/part_numbers.rs core/vcs/src/library/numbers.rs
# check-all sources: core/model-api/src/order_list.rs core/vcs/src/library/api.rs tools/cli
# check-all sources: tools/ui-scripts/order-list.mitcad-ui tools/ui-scripts/order-list-library.json
# check-all sources: tools/ui-scripts/order-list-fastener.json
# Order List… of the Bill of Materials (mitcad#6166) through the real UI, by
# the steps of tools/ui-scripts/order-list.mitcad-ui, with the region
# Finland and Würth's shop chosen in Preferences. The design, which
# mitcad-cli makes from a local git library (no network): two M6x20 screws
# in 8.8 and one in A2, 25 M6 nuts, an M6x20 screw whose material is open
# (two articles), a purchased bushing without an article and 25 rivets of
# Acme, whose part numbers mean packs in this test (mitcad#6313). My Part
# Numbers has Acme's number of the nut, 10 pieces in a pack (mitcad#6391):
#   - a line per article, the pieces summed; the bushing and the rivets in
#     the list of parts not ordered; the open screw waits;
#   - Copy and Save as CSV… give the same text: a part number with both of
#     its spaces and its leading zeros, and how many parts are left out;
#   - the article chosen for the open screw is one undo step of the design
#     and joins its line; Choose Again takes it back;
#   - Acme's list: the pieces and a Packs field per line, the nuts' filled
#     with 3 from My Part Numbers, the others' empty and not copied until
#     the packs are typed; a number typed over the 3 is the CSV's, under the
#     heading Packs; a cleared field waits, and is filled again when the list
#     is read again; the Bill of Materials' filters.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-order-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-order-list.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache MITCAD_PRINT_LIBRARY_DIR=$work/print-library
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; exit 1; }; }

# The library: the fastener's design with its rows' articles.
library=$work/fasteners
mkdir -p "$library/fasteners"
cp "$here/ui-scripts/order-list-library.json" "$library/mitcad-library.json"
printf 'CC0-1.0\n' > "$library/LICENSE"
made "$cli" run "$here/ui-scripts/order-list-fastener.json" --save "$library/fasteners/fastener.mitcad"
made "$cli" library check "$library"
made git -C "$library" init -q
made git -C "$library" add -A
made git -C "$library" -c user.name=T -c user.email=t@example.invalid commit -q -m "Fasteners"
made git -C "$library" tag v1.0.0
made "$cli" library fetch "$library"

# My Part Numbers: Acme's number of the nut, which the library has none of.
printf 'Designation;Supplier;Part Number;Pieces in Pack\nTP 1 M6;Acme;N-6;10\n' > "$work/numbers.csv"
made "$cli" library numbers import "$work/numbers.csv"

# The design: C1 the bushing, then the fasteners.
insert() {
  printf '  {"cmd": "insert_component", "library": {"id": "test-fasteners", "url": "%s", "rev": "v1.0.0",' "$library"
  printf ' "component": "fastener", "config": "%s"}}' "$1"
}
{
  printf '[\n  {"cmd": "create_component", "name": "Bushing", "activate": false},\n'
  printf '  {"cmd": "set_property", "owner": "C1", "set": "Bill of Materials", "key": "BOM Structure",'
  printf ' "value": "Purchased"},\n'
  insert "M6x20 8.8"; printf ',\n'
  insert "M6x20 8.8"; printf ',\n'
  insert "M6x20 A2"; printf ',\n'
  insert "M6"; printf ',\n'
  for _ in $(seq 24); do
    printf '  {"cmd": "copy_occurrence", "occurrence": "TP 1 M6:1"},\n'
  done
  insert "M6x20"; printf ',\n'
  printf '  {"cmd": "add_purchased_item", "designation": "Rivet", "quantity": "25", "supplier": "Acme",'
  printf ' "part_number": "R-4"}\n]\n'
} > "$work/order.json"
made "$cli" run "$work/order.json" --save "$work/order.mitcad"

mkdir -p "$UI_CONFIG/Mitcad"
printf '[suppliers]\nregion=FI\nshops=wurth\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_TEST_WORK=$work MITCAD_TEST_PACK_SUPPLIERS=acme
export MITCAD_TEST_INPUT=$here/ui-scripts/order-list.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/order.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'order list driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail 'a step failed'
fi
ui_expect_log 'TestDriver: done' 'every step of the order list passed'
# The saved file outside the application: both spaces, the leading zeros and
# CRLF line ends.
grep -q $'^"00846  20",2,"TP 1 M6x20 8.8"\r$' "$work/order.csv" ||
  { cat -A "$work/order.csv" >&2; ui_fail 'the CSV has no line of the article with two spaces'; }
echo 'ok   the CSV keeps both spaces of the part number'
# The supplier by the pack: the packs typed (over the filled 3 for the
# nuts), no line with its pieces.
if ! head -n 1 "$work/packs.csv" | grep -q '"Part Number","Packs","Designation"' ||
  ! grep -q $'^"N-6",4,"TP 1 M6"\r$' "$work/packs.csv" || ! grep -q $'^"R-4",3,"Rivet"\r$' "$work/packs.csv" ||
  grep -Eq '"(R-4|N-6|A-620)",(25|2),' "$work/packs.csv"; then
  cat -A "$work/packs.csv" >&2
  ui_fail 'the CSV of a supplier by the pack does not have the typed packs alone'
else
  echo 'ok   the CSV has the packs typed and never the pieces for them'
fi
ui_finish 'UI order list'
