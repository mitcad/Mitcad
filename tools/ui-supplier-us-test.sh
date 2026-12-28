#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/library/PartPicker.cpp app/library/OptionChooser.cpp app/library/SupplierShops.cpp
# check-all sources: app/library/SupplierPartsDialog.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/library/PlacingOptions.cpp app/library/RowDetails.cpp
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
#      in these sizes.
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
"$CLI" library fetch "$LIB" > "$WORK/fetch.log" 2>&1 ||
  { cat "$WORK/fetch.log"; ui_fail "the library fetch failed"; }

mkdir -p "$UI_CONFIG/Mitcad"
printf '[suppliers]\nregion=US\nshops=mcmaster\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --demo

echo "--- 1. The grid shows the components that McMaster-Carr sells"
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Part picker supplier to start: mcmaster" "the grid's Supplier filter starts with the shop"
ui_expect_new "Library browser selected mitcad-parts/" "a component chosen in the grid"
TILES=""
for _ in $(seq 50); do
  TILES=$(grep "^Part picker tiles: " "$UI_LOG" | tail -1)
  [[ $TILES == *"mitcad-parts/iso4762"* && $TILES == *"mitcad-parts/inch-hex-nut"* &&
     $TILES != *"mitcad-parts/iso7089"* && $TILES != *"mitcad-parts/iso4029"* ]] && break
  sleep 0.2
done
for id in iso4762 inch-hex-nut; do
  [[ $TILES == *"mitcad-parts/$id"* ]] || ui_fail "$id, which has articles, is not in the grid: '$TILES'"
done
for id in iso7089 iso4029; do
  [[ $TILES != *"mitcad-parts/$id"* ]] || ui_fail "$id, which has no article, is in the grid: '$TILES'"
done
echo "ok   $TILES"

echo "--- 2. Their sizes only, and the article's product page"
ui_mark
ui_step "search 4762"                       eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "4762"'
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
