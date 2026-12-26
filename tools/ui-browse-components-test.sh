#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/library app/MainWindow.cpp tools/cli
# Insert from Library as one window (mitcad#4070; Browse Components of
# mitcad#1283 and GitHub #136 before) through the real UI, with local
# folder sources only (no network) and MitCad Cloud off: a library of a
# block and one of a plate.
#   1. Tools › Libraries lists Insert from Library… once, as its first
#      entry; it opens the one window, titled Insert from Library, without
#      tabs: its Source filter offers All sources, Installed and My own
#      (Community only while MitCad Cloud is on).
#   2. The window's Library Sources… opens the Library Sources window (the
#      menu's): the default source (the parts library alone, no community
#      index) removed, the two libraries added as folders; back in the
#      window Update fetches both.
#   3. Both components listed in the one view; the search "plate" selects
#      Boss plate, the button Insert, and Insert places it.
#   4. The window opened again from the menu: the Favorites group empty
#      says how to star; the block starred, then Favorites lists it.
#      Insert from Library and Community Library open the same window
#      (Community Library with All sources while MitCad Cloud is off).
#   5. The Floating layout (--chrome=floating): Tools › Libraries lists
#      Insert from Library… once and opens the window.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browse-components-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-browse-components.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_LIBRARIES_DIR=$WORK/cache
BLOCKS=$WORK/blocks
PLATES=$WORK/plates
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# logged_after "text" sed-expression: the last line since the mark with
# the text, through the expression.
logged_after() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1" | tail -1 | sed "$2"
}

# libraries_menu: Tools › Libraries opened (Alt+T, L); its entries checked:
# Insert from Library… once, first; Browse Components… and Community
# Library… not in it.
libraries_menu() {
  local menu count
  ui_mark
  ui_step "the Tools menu (Alt+T)"         ui_key alt+t
  ui_expect_new "Tools menu: " "the Tools menu opened"
  ui_step "Libraries (L)"                  ui_key l
  ui_expect_new "Libraries menu: " "the Libraries menu opened"
  menu=$(logged_after "Libraries menu: " 's/.*Libraries menu: //')
  count=$(grep -o "Insert from Library…" <<< "$menu" | wc -l)
  [ "$count" -eq 1 ] || ui_fail "Insert from Library… is $count times in the Libraries menu: '$menu'"
  [[ $menu == "Insert from Library… | - | "* ]] || ui_fail "Insert from Library… is not the menu's first entry: '$menu'"
  # Submit to Community Library… (mitcad#2776) is another command.
  [[ $menu != *"Browse Components"* && $menu != *"| Community Library…"* ]] ||
    ui_fail "the Libraries menu still has Browse Components or Community Library: '$menu'"
  echo "ok   Insert from Library… once, first: $menu"
}

# make_library folder id name component title category: a library of one
# component (the boss test design), recorded with git.
make_library() {
  "$CLI" library init "$1" --id "$2" --name "$3" --license CC0-1.0 > /dev/null || ui_fail "library init $2"
  "$CLI" library add "$1" "$ROOT/tools/cli/tests/v1_boss.mitcad" --id "$4" --name "$5" --category "$6" \
    --license CC0-1.0 > /dev/null || ui_fail "library add $4"
  "$CLI" library check "$1" > /dev/null || ui_fail "the library $2 has errors"
  g "$1" add -A
  g "$1" commit -q -m "Parts"
}

# The block's library and the plate's, both sources.
make_library "$BLOCKS" test-blocks "Test blocks" block "Test block" blocks
make_library "$PLATES" test-plates "Test plates" boss-plate "Boss plate" plates

ui_start_display
ui_start_app --demo

echo "--- 1. Tools › Libraries: Insert from Library… once"
libraries_menu
ui_mark
ui_step "Insert from Library… (I)"        ui_key i
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Library browser sources: All sources | Installed | My own" \
  "one window, the Source filter without Community while MitCad Cloud is off"
ui_expect_new "Library browser source: all" "All sources first"
ui_expect_new "Part picker opened: 0 parts for Insert from Library" "one window, titled Insert from Library"
grep -qF "Library browser view" "$UI_LOG" && ui_fail "the window still has views (mitcad#4070)"

echo "--- 2. Library Sources… from the window"
ui_mark
ui_step "Library Sources… (Alt+B)"        ui_key alt+b
ui_focus_dialog '^Library Sources$'
ui_expect_new "Library browser: Library Sources opened" "the window's button opened it"
ui_expect_new "Library source https://github.com/mitcad/parts.git (on): not fetched" \
  "the window of Tools › Libraries › Library Sources…: the default source listed"
grep -qF "community-index" "$UI_LOG" && ui_fail "the community index is still a default source"
ui_step "remove the default (Alt+R)"       ui_key alt+r
ui_expect_new "Library source removed: https://github.com/mitcad/parts.git" "the default removed"
for url in "$BLOCKS" "$PLATES"; do
  ui_step "Add URL (Alt+A)"                ui_key alt+a
  ui_focus_dialog '^Add Library$'
  ui_step "the folder"                     eval 'ui_type_text "$url"; ui_key Return'
  ui_focus_dialog '^Library Sources$'
done
ui_expect_new "Library source added: $PLATES" "the two libraries added"
ui_step "close (Alt+C)"                    ui_key alt+c
ui_focus_dialog '^Insert from Library$'
ui_mark
ui_step "Update (Alt+U)"                   ui_key alt+u
ui_expect_new "Library fetched: library Test blocks (test-blocks) from $BLOCKS" "the block's library fetched" 30
ui_expect_new "Library fetched: library Test plates (test-plates) from $PLATES" "the plate's library fetched" 30
ui_expect_new "Library fetch of 2 source(s): 0 failed" "no failures" 30
ui_library_updated "report: Updated: Test blocks "

echo "--- 3. One view: both components, Insert"
ui_expect_new "Library search '': 2 components, 0 hidden by the licence" "both libraries' components in one view"
ui_expect_new "Library browser button: Insert" "Insert for a component"
ui_mark
ui_step "search plate"                     eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "plate"'
ui_expect_new "Library search 'plate': 1 components, 0 hidden by the licence" "the search finds the plate"
ui_expect_new "Library browser selected test-plates/boss-plate: version " "Boss plate selected"
ui_mark
ui_step "Insert (Alt+I)"                   ui_key alt+i
ui_focus_main
ui_expect_new "Part picker chose test-plates/boss-plate" "chosen in the window"
ui_expect_new "Command Place Component started" "Place Component opens (mitcad#6923)"
ui_step "place it at the origin (Enter)"   ui_key Return
ui_expect_new "Inserted component Boss plate (linked) from test-plates " "Boss plate inserted"

echo "--- 4. Favorites in the group tree, and the other commands"
libraries_menu
ui_mark
ui_step "Insert from Library… (I)"        ui_key i
ui_focus_dialog '^Insert from Library$'
ui_mark
ui_step "Favorites (Alt+O, F)"            eval 'ui_key alt+o; ui_sync; ui_type_ahead "F"'
ui_expect_new "Part picker group Favorites: 0 parts" "nothing starred yet"
ui_expect_new "Library browser empty: no favorites" "its empty list says how to star"
ui_mark
ui_step "All components (Alt+O, A)"       eval 'ui_key alt+o; ui_sync; ui_type_ahead "A"'
ui_expect_new "Part picker group All components: " "every component"
ui_step "search block"                     eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "block"'
ui_expect_new "Library browser selected test-blocks/block: version " "the block selected"
ui_mark
ui_step "star it (Ctrl+D)"                 ui_key ctrl+d
ui_expect_new "Part picker star block on" "the block starred"
ui_step "clear the search"                 eval 'ui_key ctrl+a; ui_key BackSpace'
ui_mark
ui_step "Favorites (Alt+O, F)"            eval 'ui_key alt+o; ui_sync; ui_type_ahead "F"'
ui_expect_new "Part picker group Favorites: 1 parts, first test-blocks/block" "Favorites lists the starred block"
ui_expect_new "Library browser selected test-blocks/block: version " "the block selected there"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Library browser source: all" "Insert from Library opens the same window"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "Community Library (command search)" ui_command "Community Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Community Library: MitCad Cloud is off, all sources shown" "Community Library while MitCad Cloud is off"
ui_expect_new "Library browser source: all" "the same window with All sources"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main

echo "--- 5. The Floating layout"
ui_stop_app
ui_start_app --demo --chrome=floating
libraries_menu
ui_mark
ui_step "Insert from Library… (I)"        ui_key i
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Library browser source: all" "the window opened in the Floating layout"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main

ui_stop_app
ui_finish "Insert from Library"
