#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build app/files app/library core/vcs/src/library core/ffi/src/libraries.rs tools/cli
# check-all sources: tools/libraries/make-profile-library.py tools/libraries/library_previews.py tools/libraries/library_tags.py tools/libraries/profiles/steel-tubes.json
# Update brings a library's newest tag to BUILD's part picker without a
# restart (mitcad#1423, GitHub mitcad/Mitcad#172: the versions were sorted
# as texts, so v2.10.0 and v2.11.0 came before v2.9.0, and after Update the
# picker still read v2.9.0). The parts library's ASTM A500 tubes, made here
# by tools/libraries/make-profile-library.py and published to a local bare
# repository:
#   1. v2.9.0 with the rectangular A500 tube only, the only source of the
#      settings and fetched by mitcad-cli before the start: Profile's part
#      picker reads mitcad-parts v2.9.0.
#   2. v2.10.0 with the square A500 tube too, pushed with its tag while the
#      application runs: Update in Insert from Library; the log names
#      v2.10.0 first and as the version the pickers read. Profile's picker,
#      opened again, reads v2.10.0 and lists more rows.
# The picker's search for these tubes is ui-tube-picker's, the clicks in
# Library Sources are ui-browse-components'.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-update-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-library-update.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_LIBRARIES_DIR=$WORK/cache
LIB=$WORK/mitcad-parts
BARE=$WORK/parts-remote.git
mkdir -p "$WORK/supplier"

# make_version ids version: the generator's library of these tubes (model
# parts: no supplier's files) in $LIB, recorded and tagged v<version>.
make_version() {
  python3 "$ROOT/tools/libraries/make-profile-library.py" --cli "$CLI" --source "$WORK/supplier" --out "$LIB" \
    --only "$1" --work "$WORK" --version "$2" --no-render --commit \
    > "$WORK/generator-$2.log" 2>&1 || { cat "$WORK/generator-$2.log"; ui_fail "the generator failed for $2"; }
}

# update version: Update in Insert from Library: the library fetched from the bare repository with
# v<version> its newest version, the one the pickers read.
update() {
  ui_mark
  ui_step "Insert from Library (command search)" ui_command "Insert from Library"
  ui_focus_dialog '^Insert from Library$'
  ui_mark
  ui_step "Update (Alt+U)"                 ui_key alt+u
  ui_expect_new "Library browser update: 1 enabled source(s)" "Update fetches the bare repository"
  ui_expect_new "Library fetched: library Mitcad parts (mitcad-parts) from $BARE; versions v$1 (" \
    "v$1 listed as the newest version" 60
  ui_expect_new "; the pickers read v$1 (" "the log names v$1 as the version the pickers read"
  ui_expect_new "Library fetch of 1 source(s): 0 failed" "no failures"
  ui_library_updated "report: Updated: Mitcad parts $1 "
  ui_step "close (Escape)"                 ui_key Escape
  ui_focus_main
}

# picker version: Profile, then its part picker from the panel's Component
# tile, reading mitcad-parts at v<version>; ROWS the parts it opened with.
picker() {
  ui_mark
  ui_step "Profile (command search)"       ui_command "Profile"
  ui_expect_new "Command Profile started" "Profile started"
  ui_expect_new "BUILD parts profile read from mitcad-parts v$1 (" "Profile reads mitcad-parts v$1"
  ui_mark
  ui_step "the part picker (the Component tile)" ui_click_logged "Panel Profile input part"
  ui_expect_new "Profile: Component button" "the Component tile opens the picker"
  ui_expect_new "Part picker opened: " "the part picker"
  ROWS=$(sed -n 's/^Part picker opened: \([0-9]*\) parts for build.profile$/\1/p' "$UI_LOG" | tail -1)
  [ -n "$ROWS" ] && [ "$ROWS" -gt 0 ] || ui_fail "the picker opened with '${ROWS:-no}' parts"
  echo "ok   $ROWS tiles"
  ui_focus_dialog '^Component Picker - Profile$'
}

# close_picker: the picker closed (Escape), then Profile (Escape).
close_picker() {
  ui_step "close the picker (Escape)"      ui_key Escape
  ui_focus_main
  ui_step "close Profile (Escape)"         ui_key Escape
  ui_sync
}

make_version hss-rect-a500 2.9.0
git clone -q --bare "$LIB" "$BARE" || ui_fail "the bare repository was not made"
"$CLI" library fetch "$BARE" --libraries "$MITCAD_LIBRARIES_DIR" > "$WORK/fetch.log" 2>&1 ||
  { cat "$WORK/fetch.log"; ui_fail "mitcad-cli library fetch"; }
ui_library_sources "$BARE"

ui_start_display
ui_start_app --no-native-dialogs

echo "--- 1. v2.9.0, fetched before the start: Profile's picker"
picker 2.9.0
FIRST=$ROWS
close_picker

echo "--- 2. v2.10.0 pushed: Update, Profile's picker reads it"
make_version hss-square-a500,hss-rect-a500 2.10.0
git -C "$LIB" push -q "$BARE" main v2.10.0 || ui_fail "v2.10.0 was not pushed"
update 2.10.0
picker 2.10.0
[ "$ROWS" -gt "$FIRST" ] || ui_fail "the picker lists $ROWS parts after Update, not more than the $FIRST of v2.9.0"
echo "ok   $ROWS tiles, $FIRST before"
close_picker
ui_stop_app

ui_finish "UI library update test"
