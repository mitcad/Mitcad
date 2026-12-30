#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/library/PartPicker.cpp app/library/OptionChooser.cpp app/library/SupplierShops.cpp
# check-all sources: app/library/SupplierPartsDialog.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/library/PlacingOptions.cpp app/library/RowDetails.cpp app/library/PartUnits.cpp app/library/PartRegions.cpp
# check-all sources: app/library/PartFilters.cpp
# check-all sources: core/model-leaves/src/supplier_shops.rs core/vcs/src/library
# check-all sources: tools/libraries/make-fastener-library.py tools/libraries/mcmaster_articles.py
# A supplier in the United States (mitcad#6333) through the real UI: the
# region United States and McMaster-Carr's shop chosen in Preferences (their
# settings, as tools/ui-library-test.sh sets Finland's by hand), and a
# library of four of the generator's fasteners in M6 and 1/4 in (a local
# git repository, no network):
#   1. Insert from Library's Supplier filter starts with McMaster-Carr: the
#      grid shows the socket head cap screw and the inch hex nut, which have
#      its articles, and not the washer and the set screw, which have none
#      in these sizes. The Units filter there (mitcad#7713): metric by the
#      millimetres of new designs, so the inch nut is hidden and counted;
#      Metric only picked in the open list is kept though it shows already
#      (mitcad#7794); each choice changes the tiles, and the choice is there
#      when the window opens again. The filters are set in the panel of
#      Filters (mitcad#7929), which the keys of its rows open there.
#      The Standards filter (mitcad#7833): North America by the locale, which
#      the test sets; each choice, both filters together with a component
#      that both hide counted once, Show All, which takes every filter off,
#      the supplier's too, and the choice after opening again.
#   2. On Place Component, where Insert leads (mitcad#6923), the socket head
#      cap screw offers the one M6 size that the supplier
#      sells, M6 x 20 in stainless steel 18-8, with the article 91292A137,
#      whose link opens the product; the inch hex nut its two materials.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-supplier-us-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-supplier-us.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_LIBRARIES_DIR=$WORK/cache
LIB=$WORK/fasteners

python3 "$ROOT/tools/libraries/make-fastener-library.py" --cli "$CLI" --out "$LIB" --sizes M6,1/4 \
  --standards iso4762,iso7089,iso4029,inch-hex-nut --version 1.0.0 --no-render --commit > "$WORK/generator.log" 2>&1 ||
  { cat "$WORK/generator.log"; ui_fail "the generator failed"; }
UNITS=$(grep -o '"unit_system": "[a-z]*"' "$LIB/mitcad-library.json" | sort | uniq -c | tr -s ' \n' ' ')
[ "$UNITS" = ' 1 "unit_system": "inch" 3 "unit_system": "metric" ' ] || ui_fail "the generator's units are '$UNITS'"
"$CLI" library fetch "$LIB" > "$WORK/fetch.log" 2>&1 ||
  { cat "$WORK/fetch.log"; ui_fail "the library fetch failed"; }

mkdir -p "$UI_CONFIG/Mitcad"
printf '[suppliers]\nregion=US\nshops=mcmaster\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
# The region of the components comes from this locale's country.
unset MITCAD_STANDARDS_REGION
LC_ALL=en_US.UTF-8 ui_start_app --demo

echo "--- 1. The grid shows the components that McMaster-Carr sells"
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Part picker supplier to start: mcmaster" "the grid's Supplier filter starts with the shop"
ui_expect_new "Library browser selected mitcad-parts/" "a component chosen in the grid"
# grid_shows "present ids" "absent ids": the last tiles logged.
grid_shows() {
  local tiles="" id wrong
  for _ in $(seq 50); do
    tiles=$(grep "^Part picker tiles: " "$UI_LOG" | tail -1)
    wrong=""
    for id in $1; do [[ $tiles == *"mitcad-parts/$id"* ]] || wrong+=" $id is missing"; done
    for id in $2; do [[ $tiles != *"mitcad-parts/$id"* ]] || wrong+=" $id is there"; done
    [ -z "$wrong" ] && { echo "ok   $tiles"; return; }
    sleep 0.2
  done
  ui_fail "the grid:$wrong: '$tiles'"
}
ui_expect_new "Part picker units metric hide 1 in All components" "metric by millimetres: the inch nut hidden, counted"
grid_shows "iso4762" "inch-hex-nut iso7089 iso4029"
ui_expect_new "Part picker standards listed: europe, north_america, all" "the regions the components name, and All"
ui_expect_new "Part picker standards north_america hide none; hidden in all 1" "North America by the locale"
# kept NAME: the setting partPicker/NAME, nothing when it is not written.
kept() {
  awk -F= -v name="$1" '/^\[/ { group = $0 } group == "[partPicker]" && $1 == name { print $2 }' \
    "$UI_CONFIG/Mitcad/Mitcad.conf"
}
ui_step "Filters at Units (Alt+N), its list (Alt+Down)" eval 'ui_key alt+n; ui_sync; ui_key alt+Down; ui_sync'
KEPT=$(kept units)
[ -z "$KEPT" ] || ui_fail "the units '$KEPT' are kept before any choice"
ui_mark
ui_step "Metric only, the one shown (Enter)" ui_key Return
ui_expect_new "Part picker units metric" "Metric only chosen, though it was shown"
KEPT=$(kept units)
[ "$KEPT" = metric ] || ui_fail "the units kept are '$KEPT', not metric"
echo "ok   no units kept before the choice, metric after it"
ui_mark
ui_step "Units (Alt+N), Inch only (Down)"   eval 'ui_key alt+n; ui_sync; ui_key Down'
ui_expect_new "Part picker units inch hide 1 in All components" "the metric screw hidden instead"
grid_shows "inch-hex-nut" "iso4762 iso7089 iso4029"
ui_mark
ui_step "All (Home)"                        ui_key Home
ui_expect_new "Part picker units both hide none" "both shown"
grid_shows "iso4762 inch-hex-nut" "iso7089 iso4029"
ui_mark
ui_step "Units (Alt+N), Metric only (Down)" eval 'ui_key alt+n; ui_sync; ui_key Down'
ui_expect_new "Part picker units metric hide 1 in All components" "Metric only chosen"
ui_mark
ui_step "All (Up)"                          ui_key Up
ui_expect_new "Part picker units both hide none" "All chosen"
grid_shows "iso4762 inch-hex-nut" "iso7089 iso4029"

# From both units on: the regions, Alt+A, in the open panel too. Europe is
# the first of the list.
ui_mark
ui_step "Standards (Alt+A), Europe (Home)"  eval 'ui_key alt+a; ui_sync; ui_key Home'
ui_expect_new "Part picker standards europe hide 1 in All components; hidden in all 1" "the ASME nut hidden for Europe"
grid_shows "iso4762" "inch-hex-nut iso7089 iso4029"
[ "$(kept standards)" = europe ] || ui_fail "the region kept is '$(kept standards)', not europe"
ui_mark
ui_step "Units (Alt+N), Metric only (Down)" eval 'ui_key alt+n; ui_sync; ui_key Down'
ui_expect_new "Part picker units metric hide 1 in All components" "the nut hidden by its units too"
grid_shows "iso4762" "inch-hex-nut iso7089 iso4029"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Part picker standards europe hide " &&
  ui_fail "the nut, which both filters hide, is counted twice"
ui_mark
ui_step "Inch only (Down)"                  ui_key Down
ui_expect_new "Part picker standards europe hide 1 in All components; hidden in all 2" \
  "the nut hidden by its region, the metric screw by its units"
grid_shows "" "iso4762 inch-hex-nut iso7089 iso4029"
ui_mark
ui_step "Show All (Escape, Alt+H)"          eval 'ui_key Escape; ui_sync; ui_key alt+h'
ui_expect_new "Part picker supplier all" "Show All sets Supplier"
ui_expect_new "Part picker units both hide none" "and Units"
ui_expect_new "Part picker standards all hide none; hidden in all 0" "and Standards"
ui_expect_new "Part picker filters: none; 0 hidden in All components" "no filter in use"
grid_shows "iso4762 inch-hex-nut iso7089 iso4029" ""
ui_mark
ui_step "Supplier (Alt+R), McMaster-Carr (Mc)" eval 'ui_key alt+r; ui_sync; ui_type_ahead "Mc"'
ui_expect_new "Part picker supplier mcmaster" "the supplier again"
grid_shows "iso4762 inch-hex-nut" "iso7089 iso4029"
ui_mark
ui_step "Standards (Alt+A), North America (Up)" eval 'ui_key alt+a; ui_sync; ui_key Up'
ui_expect_new "Part picker standards north_america hide none; hidden in all 0" "North America chosen"
ui_mark
ui_step "All (Down)"                        ui_key Down
ui_expect_new "Part picker standards all hide none; hidden in all 0" "All chosen"

echo "--- 2. Their sizes only, and the article's product page"
ui_mark
ui_step "search 4762 (Escape, Alt+S)"       eval 'ui_key Escape; ui_sync; ui_key alt+s; ui_sync; xdotool type --delay 40 "4762"'
ui_expect_new "Library search '4762': 1 components" "the search finds the socket head cap screw"
ui_expect_new "Library browser selected mitcad-parts/iso4762: version " "its details are there"
ui_mark
ui_step "Insert (Alt+I)"                    ui_key alt+i
ui_focus_main
ui_expect_new "Command Place Component started" "Place Component opens"
# The one row of the supplier's: the chooser is on it, not on the default.
ui_expect_new "Placing options row M6x20 18-8: designation ISO 4762 M6x20, 18-8; supplier part numbers " \
  "M6 x 20 in stainless steel 18-8 offered"
FILTER=$(grep "^Placing options filters start: Standard All, Supplier mcmaster: 1 of " "$UI_LOG" | tail -1)
[ -n "$FILTER" ] || ui_fail "the screw's sizes are not the supplier's one: $(grep '^Placing options filters start: ' "$UI_LOG")"
echo "ok   $FILTER"
ui_expect_new "Placing options articles at " "Supplier Articles on the card"
ui_mark
ui_step "Supplier Articles (click)"         ui_click_logged "Placing options articles"
ui_focus_dialog '^Supplier Articles - ISO 4762 M6x20, 18-8$'
ui_expect_new "Supplier parts of M6x20 18-8: 1 of 1 articles linked in US" "its article linked in the United States"
ui_step "its part number (Right), Open Link (Alt+L)" eval 'ui_key Right; ui_sync; ui_key alt+l'
ui_expect_new "Supplier link opened: https://www.mcmaster.com/product/91292A137" "the link opens the product"
ui_step "close (Escape)"                    ui_key Escape
ui_focus_main
ui_step "close Place Component (Escape)"    ui_key Escape
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Part picker units both hide none" "the choice remembered, over the millimetres"
ui_expect_new "Part picker standards all hide none; hidden in all 0" "the region remembered, over the locale"
ui_step "search hex nut"                    eval 'ui_key alt+s; ui_sync; ui_key ctrl+a; xdotool type --delay 40 "hex nut"'
ui_expect_new "Library browser selected mitcad-parts/inch-hex-nut: version v1.0.0 (" "the inch hex nut"
ui_mark
ui_step "Insert (Alt+I)"                    ui_key alt+i
ui_focus_main
ui_expect_new "Command Place Component started" "Place Component opens"
# 1/4-20 in Grade 5 and in Grade 8, of two threads in three materials.
ui_expect_new "Placing options filters start: Standard All, Supplier mcmaster: 2 of 6 rows" "the nut's sizes are the supplier's two"
ui_expect_new "Placing options row 1/4-20 UNC: designation ASME B18.2.2 hex nut 1/4-20 UNC; supplier part numbers " \
  "the nut of Grade 5, zinc plated"
ui_step "close Place Component (Escape)"    ui_key Escape

ui_stop_app
ui_finish "a supplier in the United States"
