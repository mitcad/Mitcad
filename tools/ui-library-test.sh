#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/library app/view
# check-all sources: app/commands/MountCommands.cpp app/MainWindowComponentOptions.cpp
# Component libraries (mitcad#64) through the real UI, with local git
# repositories only (no network):
#   1. Publish to Library's Git library (advanced) section (mitcad#2907):
#      the demo block added to a new library of one's own in a folder
#      chosen by hand (made, recorded as a version), pushed to a bare
#      repository (no index entry: the community index went, mitcad#4070).
#   2. Library Sources: the default source removed (it is not fetched), a
#      parts library's fasteners made by the generator (v1.0.0, then v1.1.0 with
#      wider M5 heads) and a library of brackets without a licence added by
#      URL, not fetched; Auto-update is off and the start-up fetches nothing
#      (mitcad#576).
#   2b. Insert from Library (mitcad#317): empty, its text says to press
#      Update; Update fetches both sources and lists the parts.
#   3. In the same window: a search for 4762, the older version v1.0.0,
#      linked; on Place Component's card, where Insert leads (mitcad#6923),
#      the default size M5x16's suppliers' articles in their table (Supplier
#      Articles, mitcad#979: several articles, the columns they fill, Copy
#      as TSV, Copy Part Number, Open Link), its volume; a nut copied.
#   4. Components in This Design: the screw still at v1.0.0 with a newer version
#      fetched, its articles' table (mitcad#979); v1.1.0 chosen, Show Changes names the wider head, Update:
#      the new volume; then another size (M6x20): renamed, its volume; the
#      parts list with the designations and licences.
#   5. Community Library (MitCad Cloud off: every source, mitcad#4070): the
#      library without a licence listed with the others (mitcad#7929); its
#      component inserted with no licence named.
#   6. A source that is no library, added in Insert from Library's Library
#      Sources...: Fetch All there and Update in the browser fetch the
#      others and report it in one warning; Update
#      searches again and keeps the selected part.
#   7. The part picker's grid, in the same window (mitcad#418): In this
#      design lists the screw, a group (Screws), a search inside it, a star
#      (the nut first in All components), Favorites, a part inserted from
#      there, and In this design after the placement.
#   8. The groups as a tree (mitcad#527): two more libraries, one's Wood
#      (a parent by id) and the other's Wood/Sheets one group listing both
#      libraries' parts, a screw in two groups (Slot profile/Screws and
#      General fasteners/Screws, beside the ISO screw) and once in
#      Favorites, Wood folded and still folded when the browser opens
#      again, then unfolded. Each group with its count; Supplier Würth
#      on: the counts under it, Wood and Slot profile (no part of
#      Würth's) hidden, shown again with every supplier (mitcad#1015).
#   9. The Standard filter, on Place Component's card (mitcad#949, mitcad#6923):
#      DIN 912 on the socket head cap screw narrows its lengths (M6x8 offered, the non-standard
#      M6x6 not), and the part inserted is named DIN 912 M6x8. The fields
#      of Standard, Supplier, Size, Length and Material start at one x (one
#      label column, mitcad#1007; Components in This Design's too, in part 4).
#  10. The suppliers' shops (mitcad#950): Preferences > Suppliers, Region
#      Finland and Würth's shop checked; Insert from Library's Supplier
#      filters then start with Würth (the grid's and the card's size
#      choosers'), and in Supplier Articles Würth's part numbers link to the product
#      in its shop.
#
# Its time (mitcad#6577): no step is slow, there are many. The libraries are
# made beside the application's start; parts 2b and 3, 6 and 7, the end of 7
# and 8, and the end of 8 and 9 share an opening of Insert from Library each
# (its other openings stay: after a placement, a fold and the suppliers'
# settings), and parts 6 and 8 open Library Sources from it (Alt+B); the keys
# go faster than the library's, and the log is read without a process for each
# look (read_log). The end prints where the time went.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-test.sh
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs
# check-all sources: tools/cli tools/libraries

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-library.XXXXXX") || exit 2
LIBRARIES_PID=""
# The process that makes the libraries ends first: it writes into the folder.
trap 'wait "$LIBRARIES_PID" 2> /dev/null; ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_LIBRARIES_DIR=$WORK/cache
# The versions the app records are by this author.
export GIT_AUTHOR_NAME="Library Tester" GIT_AUTHOR_EMAIL=tester@example.invalid
export GIT_COMMITTER_NAME="Library Tester" GIT_COMMITTER_EMAIL=tester@example.invalid
LIB=$WORK/fasteners
OTHER=$WORK/brackets
MINE=$WORK/mine
BARE=$WORK/mine-remote.git
WOOD=$WORK/wood
SHEETS=$WORK/sheets
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The keys of the test and of the library's helpers, faster than the 20 to
# 80 ms the callers give: the test types several hundred characters. The
# application takes them in order from the X server, and each step's sync
# waits until it has.
xdotool() {
  if [ "${2:-}" = --delay ]; then
    case $1 in
      type) set -- type --delay 12 "${@:4}" ;;
      key) set -- key --delay 20 "${@:4}" ;;
    esac
  fi
  command xdotool "$@"
}

# ui_type_ahead "text": in place of the library's, which waits 0.5 s before
# every search so that Qt (400 ms) does not join it to the one before. Here
# the 0.5 s count from when the application had handled that one (the sync),
# so a search long after it does not wait.
TYPED_AHEAD=0
ui_type_ahead() {
  local left
  ui_now_ms
  left=$((500 - (UI_NOW_MS - TYPED_AHEAD)))
  [ "$left" -le 0 ] || sleep "$(printf '0.%03d' "$left")"
  xdotool type --delay 12 "$1"
  ui_sync
  ui_now_ms
  TYPED_AHEAD=$UI_NOW_MS
}

# The application's log read by the shell itself, each line once: the
# library's helpers read it whole again with grep, tail, wc and sleep, a
# process each, several thousand in this test (mitcad#6577). read_log takes the
# lines since it last looked; the counts and the lines since the mark are
# what the helpers below ask. In the test's own shell only: a subshell
# would take lines from it.
SYNCS=0
JOBS_BEGUN=0
JOBS_ENDED=0
LOG_LINES=0
LOG_CRASHED=0
LOG_IDENTIFIER=0
LOG_PART=""
LOG_SINCE_MARK=""
read_log() {
  local line
  [ -n "${LOG_FD:-}" ] || exec {LOG_FD}< "$UI_LOG"
  # The last line may still be on its way: kept until its end comes.
  while IFS= read -r -u "$LOG_FD" line || { LOG_PART+=$line; false; }; do
    line=$LOG_PART$line
    LOG_PART=""
    LOG_LINES=$((LOG_LINES + 1))
    LOG_SINCE_MARK+=$line$'\n'
    case $line in
      "Sync "[0-9]*) SYNCS=$((SYNCS + 1)) ;;
      *"Computing "*" started") JOBS_BEGUN=$((JOBS_BEGUN + 1)) ;;
      *"Computing "*" done in "[0-9]*" ms"* | *"Computing "*" cancelled after "[0-9]*" ms"*)
        JOBS_ENDED=$((JOBS_ENDED + 1)) ;;
      "Identifier in visible text: "*) LOG_IDENTIFIER=1 ;;
      *SIGSEGV* | *SIGABRT* | *"terminate called"* | *Aborted* | *"Segmentation fault"*) LOG_CRASHED=1 ;;
    esac
  done
}

# nap SECONDS: a pause without a process (a read of a pipe nothing writes to).
exec {NAP_FD}<> <(:)
nap() { read -r -t "$1" -u "$NAP_FD" || true; }

# The library's helpers over read_log, their waits and messages as there.
# Where the quick look does not find it, the library's own goes on.
eval "library_$(declare -f ui_expect_new)"
eval "library_$(declare -f ui_guard_check)"
eval "library_$(declare -f ui_command)"
SYNC_MS=0
SEARCH_MS=0
SEARCHES=0
ui_sync() {
  local before i began
  ui_now_ms
  began=$UI_NOW_MS
  read_log
  before=$SYNCS
  command xdotool key Pause
  for ((i = 1; i <= ${UI_SYNC_WAIT:-20} * 50; i++)); do
    read_log
    if [ "$SYNCS" -gt "$before" ]; then
      ui_now_ms
      SYNC_MS=$((SYNC_MS + UI_NOW_MS - began))
      return 0
    fi
    [ "$i" = 50 ] && command xdotool key --window "${1:-$UI_WINDOW}" Pause 2> /dev/null
    # A crashed or ended app does not answer.
    [ $((i % 10)) = 0 ] && ui_crashed && return 0
    nap 0.02
  done
  echo "note: no answer to the sync key in ${UI_SYNC_WAIT:-20} s"
}
ui_wait_idle() {
  local i
  for ((i = 1; i <= 315; i++)); do
    read_log
    [ "$JOBS_BEGUN" -le "$JOBS_ENDED" ] && return 0
    if [ "$i" -le 20 ]; then nap 0.05; else nap 0.2; fi
  done
  echo "note: the app was still computing after 60 s"
}
ui_crashed() {
  read_log
  [ "$LOG_CRASHED" = 1 ] || ! kill -0 "$UI_RUNNER" 2> /dev/null
}
ui_guard_check() {
  read_log
  [ "$LOG_IDENTIFIER" = 0 ] || library_ui_guard_check "$@"
}
ui_mark() {
  read_log
  UI_MARK=$LOG_LINES
  LOG_SINCE_MARK=""
}
ui_expect_new() {
  local i
  for ((i = 1; i <= 20; i++)); do
    read_log
    if [[ $LOG_SINCE_MARK == *"$1"* ]]; then
      echo "ok   $2"
      return
    fi
    nap 0.05
  done
  library_ui_expect_new "$@"
}
ui_command() {
  local began
  ui_now_ms
  began=$UI_NOW_MS
  library_ui_command "$@"
  ui_now_ms
  SEARCH_MS=$((SEARCH_MS + UI_NOW_MS - began))
  SEARCHES=$((SEARCHES + 1))
}

# The fasteners have mount frames (mitcad#1197): Insert starts Place
# Component, and Enter without a pick drops the part in at the origin as
# before; drop_in presses it, closed is Escape after the drop-in's lines.
drop_in() {
  ui_expect_new "Command Place Component started" "Place Component for a fastener's mount frame"
  ui_step "drop it in (Enter)"             ui_key Return
}
closed() { ui_step "close Place Component (Escape)" ui_key Escape; }
# place_card: Place by a click, once a field of the card has the keys.
place_card() { ui_step "Place (click)" ui_click_logged "Panel Place Component OK"; }

# field_names "edges": "Version, Standard, ..." of "Version 96, Standard 96, ...".
field_names() {
  local names="" entry
  local -a entries
  IFS=',' read -ra entries <<< "$1"
  for entry in "${entries[@]}"; do
    entry=${entry# }
    names+="${names:+, }${entry% *}"
  done
  echo "$names"
}

# check_field_edges "names" "what" ["Library"]: the last "Library fields at
# x: Version 96, Standard 96, ..." line (of the prefix given) names these fields (a pattern), in this order
# (waited for: the rows may come after the first line), and their left
# edges are one x (one label column, mitcad#1007).
check_field_edges() {
  local edges="" names="" first="" entry prefix=${3:-Library}
  local -a entries
  for _ in $(seq 30); do
    edges=$(grep "^$prefix fields at x: " "$UI_LOG" | tail -1 | sed "s/^$prefix fields at x: //")
    names=$(field_names "$edges")
    # shellcheck disable=SC2053 # $1 is a pattern
    [[ $names == $1 ]] && break
    sleep 0.2
  done
  # shellcheck disable=SC2053
  [[ $names == $1 ]] || ui_fail "$2: the fields are '$names', not '$1'"
  IFS=',' read -ra entries <<< "$edges"
  for entry in "${entries[@]}"; do
    entry=${entry# }
    if [ -z "$first" ]; then
      first=${entry##* }
    fi
    [ "${entry##* }" = "$first" ] || ui_fail "$2: ${entry% *} starts at x ${entry##* }, not at $first: '$edges'"
  done
  echo "ok   $2: $names start at x $first"
}

# make_libraries: the libraries that parts 2 and 8 add. They are made while
# the application starts and part 1 runs, which need none of them.
make_libraries() {
  local tree
  # The parts library's fasteners: v1.0.0, then v1.1.0 with the M5 heads 8.7 mm wide.
  python3 "$ROOT/tools/libraries/make-fastener-library.py" --cli "$CLI" --out "$LIB" --sizes M5,M6 \
    --standards iso4762,iso4032 --version 1.0.0 --commit > /dev/null || ui_fail "the generator failed"
  sed -i 's/"dk": "8.5 mm"/"dk": "8.7 mm"/' "$LIB/screws/iso4762.mitcad"
  g "$LIB" commit -q -am "Wider M5 heads"
  g "$LIB" tag v1.1.0
  # A library without a licence.
  "$CLI" library init "$OTHER" --id test-brackets --name "Test brackets" > /dev/null || ui_fail "library init"
  "$CLI" library add "$OTHER" "$ROOT/tools/cli/tests/v1_boss.mitcad" --id boss-bracket --name "Boss bracket" \
    --category brackets > /dev/null || ui_fail "library add"
  g "$OTHER" add -A
  g "$OTHER" commit -q -m "Brackets"
  # Part 8's two: Wood (a parent by id) with its Beams, and a screw made for
  # the slot in two groups, Slot profile/Screws and General fasteners/Screws
  # (the parts library's group of that name); the other's Wood/Sheets in the
  # same Wood.
  mkdir -p "$WOOD/beams" "$WOOD/slot-screws" "$SHEETS/sheets"
  cp "$ROOT/tools/cli/tests/v1_boss.mitcad" "$WOOD/beams/beam.mitcad"
  cp "$ROOT/tools/cli/tests/v1_boss.mitcad" "$WOOD/slot-screws/slot-screw.mitcad"
  cp "$ROOT/tools/cli/tests/v1_boss.mitcad" "$SHEETS/sheets/plywood.mitcad"
  cat > "$WOOD/mitcad-library.json" <<'EOF'
{"format": "mitcad-library", "version": 1, "id": "test-wood", "name": "Test wood", "license": "MIT",
 "categories": [{"id": "wood", "name": "Wood"}, {"id": "beams", "name": "Beams", "parent": "wood"},
                {"id": "slot-screws", "name": "Slot profile/Screws"},
                {"id": "general-screws", "name": "General fasteners/Screws"}],
 "components": [
   {"id": "beam", "path": "beams/beam.mitcad", "name": "Beam test", "category": "beams"},
   {"id": "slot-screw", "path": "slot-screws/slot-screw.mitcad", "name": "Slot screw test",
    "category": ["slot-screws", "general-screws"]}]}
EOF
  cat > "$SHEETS/mitcad-library.json" <<'EOF'
{"format": "mitcad-library", "version": 1, "id": "test-sheets", "name": "Test sheets", "license": "MIT",
 "categories": [{"id": "sheets", "name": "Wood/Sheets"}],
 "components": [{"id": "plywood", "path": "sheets/plywood.mitcad", "name": "Plywood test", "category": "sheets"}]}
EOF
  for tree in "$WOOD" "$SHEETS"; do
    printf 'MIT\n' > "$tree/LICENSE"
    "$CLI" library check "$tree" > /dev/null || ui_fail "the library $tree has errors"
    g "$tree" init -q
    g "$tree" add -A
    g "$tree" commit -q -m "Parts"
  done
}
make_libraries &
LIBRARIES_PID=$!
git init -q --bare "$BARE"

ui_start_display
ui_start_app --demo

echo "--- 1. Publish to Library"
ui_mark
ui_step "Publish to Library (command search)" ui_command "Publish to Library"
ui_focus_dialog '^Publish to Library$'
# A git library (mitcad#2907): behind Git library (advanced), the new
# library named under New library, the ids made from the names.
ui_step "Git library (Alt+D)"              ui_key alt+d
ui_expect_new "Publish to Library: git section opened" "the git section opened"
ui_step "the folder"                       eval 'ui_key alt+f; ui_type_text "$MINE"'
ui_step "the library's name"               eval 'ui_key alt+n; ui_type_text "My parts"'
ui_step "its name"                         eval 'ui_key alt+m; ui_key ctrl+a; ui_type_text "Demo block"'
ui_step "its category"                     eval 'ui_key alt+g; ui_type_text "blocks"'
ui_step "its tags"                         eval 'ui_key alt+t; ui_type_text "block, demo"'
ui_step "Add to Folder (Alt+E)"            ui_key alt+e
ui_expect_new "Publish: Made the library my-parts in $MINE" "the library made"
ui_expect_new "Publish: Added demo-block to the library, recorded as version " "added and recorded"
ui_step "the remote"                       eval 'ui_key alt+r; ui_type_text "$BARE"'
ui_step "Push (Alt+U)"                     ui_key alt+u
ui_expect_new "Publish: Pushed the library." "pushed" 30
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main
"$CLI" library check "$MINE" > /dev/null || ui_fail "the published library has errors"
[ -f "$MINE/previews/demo-block.png" ] || ui_fail "no preview image in the library"
git -C "$BARE" log --oneline main | grep -q "Add demo-block" || ui_fail "the version was not pushed"
echo "ok   the library checks, has a preview, and its version is in the remote"

wait "$LIBRARIES_PID" || ui_fail "the test's libraries were not made"

echo "--- 2. Library Sources"
ui_mark
ui_step "Library Sources (command search)" ui_command "Library Sources"
ui_focus_dialog '^Library Sources$'
ui_expect_new "Library source https://github.com/mitcad/parts.git (on): not fetched" "the default source listed"
ui_expect_new "Library source https://github.com/mitcad/parts.git (on): not fetched; versions ; auto-update off" \
  "Auto-update is off for the default (mitcad#576)"
grep -qF "community-index" "$UI_LOG" && ui_fail "the community index is still a default source (mitcad#4070)"
ui_step "remove the default (Alt+R)"       ui_key alt+r
ui_expect_new "Library source removed: https://github.com/mitcad/parts.git" "the default removed"
for url in "$LIB" "$OTHER"; do
  ui_step "Add URL (Alt+A)"                ui_key alt+a
  ui_focus_dialog '^Add Library$'
  ui_step "the URL"                        eval 'ui_type_text "$url"; ui_key Return'
  ui_focus_dialog '^Library Sources$'
done
ui_expect_new "Library source added: $OTHER" "the sources added"
ui_step "close (Alt+C)"                    ui_key alt+c
ui_focus_main
# No source has Auto-update: the start-up did no fetch (mitcad#576).
grep -qF "Library auto-update" "$UI_LOG" && ui_fail "a start-up fetch ran although no source has Auto-update"
echo "ok   no start-up fetch without Auto-update"

echo "--- 2b. Insert from Library: empty until Update (mitcad#317)"
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Library search '': 0 components, 0 hidden by the licence" "nothing listed before a fetch"
ui_expect_new "Library browser empty: nothing fetched yet, press Update" "the empty list says to press Update"
ui_mark
ui_step "Update (Alt+U)"                   ui_key alt+u
ui_expect_new "Library browser update: 2 enabled source(s)" "Update fetches the enabled sources"
ui_expect_new "Library fetched: library Mitcad parts (mitcad-parts) from $LIB; versions v1.1.0 (" \
  "the parts library fetched" 30
ui_expect_new "Library fetched: library Test brackets (test-brackets) from $OTHER" "the brackets fetched" 30
ui_expect_new "Library fetch of 2 source(s): 0 failed" "no failures"
ui_library_updated "report: Updated: Mitcad parts 1.1.0 Test brackets "
# In the libraries' order, the one without a licence too (mitcad#7929).
ui_expect_new "Part picker tiles: test-brackets/boss-bracket, mitcad-parts/iso4762, mitcad-parts/iso4032" \
  "the results list both libraries' parts"
ui_expect_new "Library browser selected test-brackets/boss-bracket: version " "the first one selected"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "^Library search '': [1-9][0-9]* components" ||
  ui_fail "no components listed after Update"
echo "ok   the search ran again with the parts"

echo "--- 3. Insert from Library"
ui_mark
ui_step "search 4762"                      eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "4762"'
ui_expect_new "Library search '4762': 1 components" "the search"
ui_expect_new "Library browser selected mitcad-parts/iso4762: version v1.1.0 (" "the newest version first"
ui_expect_new ", size -, licence CC0-1.0" "no size chosen here (mitcad#6923), and the licence"
ui_step "the older version (Alt+V, Down)"  eval 'ui_key alt+v; ui_sync; ui_key Down'
ui_expect_new "Library browser selected mitcad-parts/iso4762: version v1.0.0 (" "v1.0.0 chosen"
ui_mark
ui_step "Insert (Alt+I)"                   ui_key alt+i
ui_focus_main
ui_expect_new "Command Place Component started" "Place Component for a fastener's mount frame"
ui_expect_new "Placing options of mitcad-parts/iso4762: M5x16" "the default size on the card"
ui_expect_new "Panel Place Component input modeled_threads at " "its choice Modeled Threads (mitcad#6716)"
ui_expect_new "Placing options articles at " "its Supplier Articles"
# The suppliers' articles of M5x16 (the generator's Würth and Etra
# articles) in their table, not as one line (mitcad#979).
ui_mark
ui_step "Supplier Articles (click)"        ui_click_logged "Placing options articles"
ui_focus_dialog '^Supplier Articles - ISO 4762 M5x16$'
ui_expect_new "Supplier parts of M5x16: " "the table of M5x16's articles"
ARTICLES=$(grep "^Supplier parts of M5x16: " "$UI_LOG" | tail -1)
COUNT=$(sed -n 's/^Supplier parts of M5x16: \([0-9]*\) articles, .*$/\1/p' <<< "$ARTICLES")
[ "${COUNT:-0}" -ge 2 ] || ui_fail "M5x16 has not several articles: '$ARTICLES'"
[[ $ARTICLES == *", columns Supplier, Supplier Part Number, Material, Finish, Checked" ]] ||
  ui_fail "not the columns the articles fill: '$ARTICLES'"
echo "ok   $ARTICLES"
ui_step "Copy as TSV (Alt+T)"              ui_key alt+t
ui_expect_new "Supplier articles copied: $COUNT rows" "every article copied"
ui_step "Copy Part Number (Alt+P)"         ui_key alt+p
ui_expect_new "Supplier part number copied: " "the first article's part number on its own"
ui_step "Open Link (Alt+L)"                ui_key alt+l
ui_expect_new "Supplier link opened: https://" "the supplier's site"
ui_expect_new "Open URL (test, not opened): https://" "opened in the browser (logged in the tests)"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main
place_card
ui_expect_new "Inserted component ISO 4762 M5x16 (linked) from mitcad-parts v1.0.0 (" "the screw inserted, linked"
ui_expect_volume "New body ISO 4762 M5x16 ([^)]*): volume \([0-9.]*\) mm3" 560.1463214427537 "the screw at v1.0.0"
# Its thread drawn as rings, though the design has none of its own
# (mitcad#6716).
ui_expect_new "Cosmetic threads shown: 1" "the linked screw's thread"
closed
ui_mark
ui_step "Insert from Library again"        ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_step "search nut"                       xdotool type --delay 40 "hexagon nut"
ui_expect_new "Library browser selected mitcad-parts/iso4032: version v1.1.0 (" "the nut"
ui_step "a copy (Alt+P), Insert (Alt+I)"   eval 'ui_key alt+p; ui_sync; ui_key alt+i'
ui_focus_main
drop_in
ui_expect_new "Inserted component ISO 4032 M5 (copy) from mitcad-parts v1.1.0 (" "the nut copied"
closed

echo "--- 4. Components in This Design"
ui_mark
ui_step "Components in This Design (search)"   ui_command "Components in This Design"
ui_focus_dialog '^Components in This Design$'
ui_expect_new "Library part ISO 4762 M5x16: mitcad-parts v1.0.0 (" "the screw's recorded version"
ui_expect_new "size M5x16, a newer version is fetched" "a newer version is there, not taken"
ui_expect_new "Library part ISO 4032 M5: mitcad-parts v1.1.0 (" "the nut"
ui_expect_new "a copy: does not follow the library" "the copy does not follow"
# The screw's articles at its recorded version (mitcad#979).
ui_mark
ui_step "Supplier Articles (Alt+A)"        ui_key alt+a
ui_focus_dialog '^Supplier Articles - '
ui_expect_new "Supplier parts of M5x16: $COUNT articles, columns Supplier, Supplier Part Number, Material, Finish, Checked" \
  "the screw's articles in Components in This Design"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_dialog '^Components in This Design$'
ui_step "v1.1.0 (Alt+V, Up)"               eval 'ui_key alt+v; ui_sync; ui_key Up'
ui_expect_new "size M5x16, to update" "the change waits"
ui_step "Show Changes (Alt+S)"             ui_key alt+s
ui_expect_new "Library changes: ISO 4762 M5x16: version v1.0.0 -> v1.1.0" "what changes"
ui_expect_new "M5x16: dk 8.5 mm -> 8.7 mm" "the wider head"
ui_step "Update (Alt+U)"                   ui_key alt+u
ui_focus_main
ui_expect_new "Updated library parts: ISO 4762 M5x16: version v1.0.0 (" "updated"
ui_expect_volume "Body ISO 4762 M5x16 ([^)]*): volume 560.146 -> \([0-9.]*\) mm3" 573.55034687 "the screw at v1.1.0"
ui_mark
ui_step "Components in This Design again"      ui_command "Components in This Design"
ui_focus_dialog '^Components in This Design$'
ui_expect_new "Library fields at x: Version " "Components in This Design logs where its fields start"
check_field_edges "Version, Standard, Supplier, Size, Length, Material" \
  "Components in This Design: Version, the filters and the size's fields line up (mitcad#1007)"
ui_step "size M6 x 20"                     eval 'ui_key alt+v; ui_sync; ui_key Tab; xdotool type --delay 80 "M6";
  ui_sync; ui_key Tab; xdotool type --delay 80 "20"'
ui_expect_new "Library size M6x20" "the size chosen"
ui_step "Update (Alt+U)"                   ui_key alt+u
ui_focus_main
ui_expect_new "Updated library parts: ISO 4762 M5x16: size M5x16 -> M6x20" "another size"
ui_expect_volume "ISO 4762 M6x20 ([^)]*): volume [0-9.]* -> \([0-9.]*\) mm3" 966.3332369294 "the M6x20 screw"
ui_mark
ui_step "Components in This Design: the list"   ui_command "Components in This Design"
ui_focus_dialog '^Components in This Design$'
ui_expect_new "Parts list row: 1 x ISO 4762 M6x20 (mitcad-parts v1.1.0 (" "the parts list's screw"
ui_expect_new "Parts list row: 1 x ISO 4032 M5 (mitcad-parts v1.1.0 (" "the parts list's nut"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main

echo "--- 5. Community Library"
ui_mark
ui_step "Community Library (command search)" ui_command "Community Library"
ui_focus_dialog '^Insert from Library$'
# MitCad Cloud is off: the Source is All (mitcad#4070).
ui_expect_new "Library browser source: all" "every source while MitCad Cloud is off"
ui_expect_new "Library search '': 3 components, 0 hidden by the licence" "the unlicensed library's too (mitcad#7929)"
ui_step "search bracket"                   eval 'ui_key alt+s; ui_type_text "bracket"'
ui_expect_new "Library browser selected test-brackets/boss-bracket: version " "its component"
ui_expect_new "licence none" "no licence named"
ui_expect_log "Library browser details license: none; Its author has not said how it may be used. " \
  "the details say what that means for sharing"
ui_mark
ui_step "Insert (Alt+I)"                   ui_key alt+i
ui_focus_main
# Without a mount frame: Place Component all the same (mitcad#6923), which
# puts it at the origin and closes.
ui_expect_new "Command Place Component started" "Place Component without a mount frame"
ui_expect_new "Placing options of test-brackets/boss-bracket: none" "no options to choose"
ui_step "place it at the origin (Enter)"   ui_key Return
ui_expect_new "Inserted component Boss bracket (linked) from test-brackets " "the community part inserted"
ui_expect_new "licence none" "no licence recorded"
ui_expect_new "Done Place Component" "the card closed"

echo "--- 6. A broken source: one warning (Fetch All, mitcad#317), Update's report (mitcad#6917)"
BROKEN=$WORK/no-such-library
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
# The part picker as the window opens (mitcad#418), for part 7.
ui_expect_new "Part picker opened: " "the results as the picker's grid"
ui_expect_new "Part picker in this design: " "the design's library parts read"
ui_expect_new "mitcad-parts/iso4762 x1" "the inserted screw in this design, once"
ui_step "its Library Sources... (Alt+B)"   ui_key alt+b
ui_focus_dialog '^Library Sources$'
ui_step "Add URL (Alt+A)"                  ui_key alt+a
ui_focus_dialog '^Add Library$'
ui_step "a folder that is no library"      eval 'ui_type_text "$BROKEN"; ui_key Return'
ui_focus_dialog '^Library Sources$'
ui_expect_new "Library source added: $BROKEN" "the broken source added"
ui_step "Fetch All (Alt+F)"                ui_key alt+f
ui_expect_new "Library fetch failed: $BROKEN: " "its fetch fails" 30
ui_expect_new "Library fetch of 3 source(s): 1 failed" "the others fetched" 30
ui_expect_new "Library source $LIB (on): Mitcad parts (mitcad-parts); versions v1.1.0" \
  "the sources shown again"
ui_focus_dialog '^Fetch Libraries$'
ui_step "close the warning (Return)"       ui_key Return
ui_focus_dialog '^Library Sources$'
ui_step "close (Alt+C)"                    ui_key alt+c
ui_focus_dialog '^Insert from Library$'
# No mark since the window opened: it may have opened on the screw, whose
# line comes only when the selection changes. The search's own line first.
ui_step "search 4762"                      eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "4762"'
ui_expect_new "Library search '4762': 1 components" "the search"
ui_expect_new "Library browser selected mitcad-parts/iso4762: version v1.1.0 (" "the screw selected"
ui_mark
ui_step "Update (Alt+U)"                   ui_key alt+u
ui_expect_new "Library browser update: 3 enabled source(s)" "Update fetches every enabled source"
ui_expect_new "Library fetch failed: $BROKEN: " "the broken one fails" 30
ui_expect_new "Library fetch of 3 source(s): 1 failed" "one failure" 30
ui_expect_new "Library search '4762': 1 components" "the search ran again"
ui_expect_new "Library browser kept the selection component|" "the selection kept"
ui_library_updated "Not updated: $BROKEN: "

echo "--- 7. The part picker in Insert from Library (mitcad#418)"
ui_mark
ui_step "clear the search"                 eval 'ui_key alt+s; ui_sync; ui_key ctrl+a; ui_key BackSpace'
ui_expect_new "Library search '': " "every part"
ui_mark
ui_step "the group Screws (Alt+O, S)"      eval 'ui_key alt+o; ui_sync; ui_type_ahead "S"'
ui_expect_new "Part picker group General fasteners/Screws: 1 parts, first mitcad-parts/iso4762" "only the screws"
ui_mark
ui_step "search 4032 in Screws"            eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "4032"'
ui_expect_new "Library search '4032': 1 components" "the search"
ui_expect_new "Part picker group General fasteners/Screws: 0 parts, first -" "the nut is not a screw"
ui_step "clear the search"                 eval 'ui_key ctrl+a; ui_key BackSpace'
ui_expect_new "Library search '': " "every part again"
ui_mark
ui_step "All components (Alt+O, A)"             eval 'ui_key alt+o; ui_sync; ui_type_ahead "A"'
ui_expect_new "Part picker group All components: " "every part"
ui_step "search hexagon nut"               eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "hexagon nut"'
ui_expect_new "Library browser selected mitcad-parts/iso4032: version " "the nut chosen in the grid"
ui_mark
ui_step "star it (Ctrl+D)"                 ui_key ctrl+d
ui_expect_new "Part picker star iso4032 on" "the nut starred"
ui_expect_new "Part picker tiles kept: " "a star changes only the star: the tiles stay (mitcad#517)"
ui_expect_new "; current mitcad-parts/iso4032" "the selection stays on the starred nut"
ui_mark
ui_step "clear the search"                 eval 'ui_key ctrl+a; ui_key BackSpace'
ui_expect_new "Library search '': " "every part again"
ui_expect_new "first mitcad-parts/iso4032" "the starred nut first"
ui_mark
ui_step "Favorites (Alt+O, F)"            eval 'ui_key alt+o; ui_sync; ui_type_ahead "F"'
ui_expect_new "Part picker group Favorites: 1 parts, first mitcad-parts/iso4032" "Favorites has the nut"
ui_step "Insert (Alt+I)"                   ui_key alt+i
ui_focus_main
ui_expect_new "Part picker chose mitcad-parts/iso4032" "chosen in the picker"
drop_in
# The nut copied in 3. has the name: the new component is "(1)".
ui_expect_new "Inserted component ISO 4032 M5 (1) (linked) from mitcad-parts " "the nut inserted"
closed
ui_mark
ui_step "Insert from Library again"        ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "mitcad-parts/iso4032 x2" "the nut in this design after the placement: the copy and this one"
ui_mark
ui_step "In this design (Alt+O, I)"        eval 'ui_key alt+o; ui_sync; ui_type_ahead "I"'
ui_expect_new "Part picker group In this design: " "the design's parts as a group"

echo "--- 8. The groups as a tree (mitcad#527)"
# The two libraries more (make_libraries), added from the same window.
ui_mark
ui_step "its Library Sources... (Alt+B)"   ui_key alt+b
ui_focus_dialog '^Library Sources$'
for url in "$WOOD" "$SHEETS"; do
  ui_step "Add URL (Alt+A)"                ui_key alt+a
  ui_focus_dialog '^Add Library$'
  ui_step "the URL"                        eval 'ui_type_text "$url"; ui_key Return'
  ui_focus_dialog '^Library Sources$'
done
ui_expect_new "Library source added: $SHEETS" "the two sources added"
ui_step "close (Alt+C)"                    ui_key alt+c
ui_focus_dialog '^Insert from Library$'
ui_mark
ui_step "Update (Alt+U)"                   ui_key alt+u
ui_expect_new "Library fetched: library Test wood (test-wood) from $WOOD" "the wood library fetched" 30
ui_expect_new "Library fetched: library Test sheets (test-sheets) from $SHEETS" "the sheets fetched" 30
ui_expect_new "source(s): 1 failed" "only the broken source fails" 30
ui_library_updated "Not updated: $BROKEN: "
ui_expect_new ", Wood/Sheets" "the groups as a tree, the other library's Sheets in the same Wood"
GROUPS_TREE=$(grep "^Part picker groups: " "$UI_LOG" | tail -1 | sed 's/^Part picker groups: //')
# Each with its count (mitcad#1015): Wood with both libraries' parts, the
# slot screw beside the ISO screw in General fasteners/Screws.
for group in "Wood (2)" "Wood/Beams (1)" "Wood/Sheets (1)" "Slot profile (1)" "Slot profile/Screws (1)" \
             "General fasteners (3)" "General fasteners/Screws (2)" "General fasteners/Nuts (1)"; do
  [[ ", $GROUPS_TREE, " == *", $group, "* ]] || ui_fail "no group $group in '$GROUPS_TREE'"
done
echo "ok   the groups as a tree: $GROUPS_TREE"
ui_mark
ui_step "the group Wood (Alt+O, W)"        eval 'ui_key alt+o; ui_sync; ui_type_ahead "W"'
ui_expect_new "Part picker group Wood: 2 parts" "Wood lists its subgroups' parts, of both libraries"
# The Supplier filter (mitcad#1015): the counts under it, the groups with
# none of the supplier's parts hidden (the test libraries' Slot profile
# and Wood's subgroups: their parts have no supplier), the fasteners'
# kept; the chosen Wood stays with (0), and the list says why it is
# empty; All shows them again.
ui_mark
ui_step "Supplier Würth (Alt+R, W)"        eval 'ui_key alt+r; ui_sync; ui_type_ahead "W"'
ui_expect_new "Part picker supplier wurth" "the Supplier filter on Würth"
ui_expect_new "Part picker groups: " "the groups with their counts under the filter"
ui_expect_new "Library browser empty: 2 hidden by the filters in Wood" \
  "the empty Wood: its two parts hidden, not 'nothing fetched'"
GROUPS_FILTERED=$(grep "^Part picker groups: " "$UI_LOG" | tail -1 | sed 's/^Part picker groups: //')
for group in "Favorites (1)" "Wood (0)" "General fasteners (2)" "General fasteners/Screws (1)" \
             "General fasteners/Nuts (1)"; do
  [[ ", $GROUPS_FILTERED, " == *", $group, "* ]] || ui_fail "no group $group under Würth in '$GROUPS_FILTERED'"
done
for group in "Wood/Beams" "Wood/Sheets" "Slot profile"; do
  [[ ", $GROUPS_FILTERED" != *", $group"* ]] || ui_fail "the empty $group is shown under Würth: '$GROUPS_FILTERED'"
done
echo "ok   the groups under Würth: $GROUPS_FILTERED"
ui_mark
ui_step "every supplier (Alt+R, All)"      eval 'ui_key alt+r; ui_sync; ui_type_ahead "All"'
ui_expect_new "Part picker supplier all" "the Supplier filter off"
ui_expect_new ", Wood (2), Wood/" "Wood and its subgroups shown again"
ui_expect_new "Part picker group Wood: 2 parts" "Wood's tiles again"
ui_mark
# Typed apart from the W above (ui_type_ahead): Qt would look for "WSlot".
ui_step "Slot profile's Screws (Alt+O, Slot, Down)" \
  eval 'ui_key Escape; ui_sync; ui_key alt+o; ui_sync; ui_type_ahead "Slot"; ui_key Down'
ui_expect_new "Part picker group Slot profile/Screws: 1 parts, first test-wood/slot-screw" \
  "the slot screw in Slot profile"
ui_mark
# One letter, the only group with it: an N typed 400 ms after the G would
# choose Nuts.
ui_step "General fasteners' Screws (Alt+O, G, Down)" \
  eval 'ui_key alt+o; ui_sync; ui_type_ahead "G"; ui_key Down'
ui_expect_new "Part picker group General fasteners/Screws: 2 parts" "the slot screw there too, beside the ISO screw"
ui_mark
ui_step "search slot screw"                eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "slot screw"'
# Only the slot screw is left, current (the browser logs a selection only
# when it changes: it may be current already); the star names it.
ui_expect_new "Part picker group General fasteners/Screws: 1 parts, first test-wood/slot-screw" "the slot screw found"
ui_mark
ui_step "star it (Ctrl+D)"                 ui_key ctrl+d
ui_expect_new "Part picker star slot-screw on" "the slot screw starred"
ui_step "clear the search"                 eval 'ui_key ctrl+a; ui_key BackSpace'
ui_expect_new "Library search '': " "every part again"
ui_mark
ui_step "Favorites (Alt+O, F)"            eval 'ui_key alt+o; ui_sync; ui_type_ahead "F"'
ui_expect_new "Part picker group Favorites: 2 parts" "the nut and the slot screw"
TILES=$(grep "^Part picker tiles: " "$UI_LOG" | tail -1)
[ "$(grep -o 'test-wood/slot-screw' <<< "$TILES" | wc -l)" -eq 1 ] ||
  ui_fail "the slot screw is not in Favorites once: '$TILES'"
echo "ok   a part in two groups is one tile in Favorites"
ui_mark
ui_step "fold Wood (Alt+O, W, Left)"       eval 'ui_key alt+o; ui_sync; ui_type_ahead "W"; ui_key Left'
ui_expect_new "Part picker group Wood folded" "Wood folded"
ui_step "close (Escape)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "Insert from Library again"        ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Wood (2) (folded)" "the fold remembered"
GROUPS_TREE=$(grep "^Part picker groups: " "$UI_LOG" | tail -1)
[[ $GROUPS_TREE != *"Wood/Beams"* ]] || ui_fail "a folded group's subgroups are shown: '$GROUPS_TREE'"
ui_mark
ui_step "unfold it (Alt+O, W, Right)"      eval 'ui_key alt+o; ui_sync; ui_type_ahead "W"; ui_key Right'
ui_expect_new "Part picker group Wood unfolded" "Wood unfolded"

echo "--- 9. The Standard filter (mitcad#949)"
# The generator's socket head cap screws name their rows' standards: with
# Standard = DIN 912 the lengths are those of DIN 912 (M6x8, which ISO 4762
# lacks, and not the non-standard M6x6), and the part inserted is named by
# that standard.
ui_step "All components (Alt+O, A)"             eval 'ui_key alt+o; ui_sync; ui_type_ahead "A"'
ui_mark
ui_step "search 4762"                      eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "4762"'
ui_expect_new "Library browser selected mitcad-parts/iso4762: version v1.1.0 (" "the socket head cap screw"
ui_mark
ui_step "Insert (Alt+I)"                   ui_key alt+i
ui_focus_main
ui_expect_new "Command Place Component started" "Place Component with its sizes"
ui_expect_new "Placing options Standard at " "its Standard filter"
ui_mark
ui_step "Standard DIN 912"                 ui_choose_text "Placing options Standard" "D"
ui_expect_new "Placing options filter: Standard DIN 912, Supplier All: " "the Standard filter narrows the rows"
# One label column (mitcad#1007): the fields of the filters and the size
# start at one x.
ui_expect_new "Placing options fields at x: Standard " "the card logs where its fields start"
check_field_edges "Standard, Supplier, Size, Length, Material" \
  "Standard, Supplier, Size, Length and Material line up" "Placing options"
ui_mark
ui_step "size M6"                          ui_choose_text "Placing options Size" "M6"
ui_expect_new "Placing options Length choices (Standard DIN 912, Supplier All): " "the lengths of M6 narrowed"
LENGTHS=$(grep "^Placing options Length choices (Standard DIN 912, Supplier All): " "$UI_LOG" | tail -1 | sed 's/^.*): //')
[[ ", $LENGTHS, " == *", 8, "* ]] || ui_fail "DIN 912's M6x8 is not offered: '$LENGTHS'"
[[ ", $LENGTHS, " != *", 6, "* ]] || ui_fail "the non-standard M6x6 is offered with DIN 912: '$LENGTHS'"
[[ $LENGTHS == "8, "* ]] || ui_fail "M6x8 is not DIN 912's shortest M6: '$LENGTHS'"
echo "ok   the lengths of M6 with DIN 912: $LENGTHS"
ui_mark
# The first length (8): Home, since a typed 8 would look on from the
# current length to 80.
ui_step "length 8 (Home in its list)"      eval 'ui_click_logged "Placing options Length"; ui_sync; ui_key Home;
  ui_sync; ui_key Return'
ui_expect_new "Placing options size M6x8" "M6x8 chosen"
ui_expect_new "Placing options row M6x8: designation DIN 912 M6x8" "the designation follows the standard"
place_card
ui_expect_new "Inserted component DIN 912 M6x8 (linked) from mitcad-parts v1.1.0" "the part named by DIN 912"
closed

echo "--- 10. The suppliers' shops (mitcad#950)"
ui_mark
ui_step "Preferences: Suppliers (command search)" ui_command "Preferences: Suppliers"
ui_focus_dialog '^Preferences$'
# The regions MitCad knows shops in, by name (mitcad#6167).
ui_expect_new "Preferences: supplier regions None, Australia, " "the Region box lists the regions"
REGIONS=$(grep "^Preferences: supplier regions " "$UI_LOG" | tail -1)
[[ $REGIONS == *", Finland, "*", Netherlands, "*", United Kingdom"* ]] || ui_fail "regions missing: '$REGIONS'"
echo "ok   $REGIONS"
ui_step "Region Finland (Alt+R, F)"         eval 'ui_key alt+r; ui_sync; ui_type_ahead "F"'
ui_step "check the first shop (Alt+S, Space)" eval 'ui_key alt+s; ui_sync; ui_key space'
# Return from the Region box: the dialog's OK (the list would take it).
ui_step "OK (Alt+R, Return)"                eval 'ui_key alt+r; ui_sync; ui_key Return'
ui_focus_main
ui_expect_new "Preferences: suppliers region FI, shops wurth" "the region and Würth's shop kept"
grep -q "^region=FI" "$UI_CONFIG/Mitcad/Mitcad.conf" || ui_fail "the settings do not keep the region"
echo "ok   the settings keep the region"
ui_mark
ui_step "Insert from Library (command search)" ui_command "Insert from Library"
ui_focus_dialog '^Insert from Library$'
ui_expect_new "Part picker supplier to start: wurth" "the grid's Supplier filter starts with the shop"
ui_step "All components (Alt+O, A)"         eval 'ui_key alt+o; ui_sync; ui_type_ahead "A"'
ui_mark
ui_step "search 4762"                       eval 'ui_key alt+s; ui_sync; xdotool type --delay 40 "4762"'
ui_expect_new "Library browser selected mitcad-parts/iso4762: version v1.1.0 (" "the socket head cap screw"
ui_mark
ui_step "Insert (Alt+I)"                    ui_key alt+i
ui_focus_main
ui_expect_new "Placing options filters start: Standard All, Supplier wurth: " \
  "the Supplier filter of the card's size choosers too"
ui_expect_new "Placing options articles at " "its Supplier Articles"
ui_mark
ui_step "Supplier Articles (click)"         ui_click_logged "Placing options articles"
ui_focus_dialog '^Supplier Articles - '
ui_expect_new " articles linked in FI" "the articles get their links in Finland"
LINKED=$(grep " articles linked in FI$" "$UI_LOG" | tail -1)
[[ $LINKED =~ :\ ([1-9][0-9]*)\ of\ ([0-9]+)\ articles ]] || ui_fail "no part number linked: '$LINKED'"
echo "ok   $LINKED"
# Würth's articles first (the filter's); the first one's part number.
ui_step "its part number (Right), Open Link (Alt+L)" eval 'ui_key Right; ui_sync; ui_key alt+l'
ui_expect_new "Supplier link opened: https://eshop.wurth.fi/product/0083" "the part number opens the product in the shop"
LINK=$(grep "^Supplier link opened: " "$UI_LOG" | tail -1)
[[ $LINK == *"%20"*".sku/fi/FI/EUR/" ]] || ui_fail "not the shop's product address: '$LINK'"
echo "ok   $LINK"
ui_step "close (Escape)"                    ui_key Escape
ui_focus_main
closed

ui_stop_app
# Where the time went (mitcad#6577), for the next look at it: the waits for
# the sync key's answer (those in the command search counted there too), and
# the command search from its key to the command chosen.
echo "note: $SYNCS syncs answered in $((SYNC_MS / 1000)) s in all;" \
  "$SEARCHES commands chosen in the command search in $((SEARCH_MS / 1000)) s in all"
ui_finish "component libraries"
