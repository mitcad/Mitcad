#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/framework/FloatingLayout.cpp app/MainWindow.cpp app/browser/BrowserController.cpp tools/cli
# check-all sources: app/files/MainWindowFiles.cpp
# The message band and the message history (mitcad#1042) through the real
# UI, on a block whose second fillet fails (r 50):
#   Floating:
#   - A click on the failures summary: Fillet2's error in the band right
#     above the timeline, as wide as it, the Browser's card above it; it is
#     still shown 8 s later; its close button (x) turns it into the stub
#     of the latest message, in the band's place.
#   - The error again, then Extrude (E): the next command closes it.
#   - Esc cancels Extrude: the hint "Command canceled." fades after about
#     6 s and leaves no stub (mitcad#3203): the band's card and row go and
#     the navigation bar moves down into their room, above the timeline.
#   - View > Message History (through the command search) opens the
#     history without the band: the newest message first, the error below
#     it; a click on the error's row selects Fillet2 (without saying its
#     error again) and closes the history. Esc closes it too.
#   - The close button (mitcad#2182): the shared close mark
#     (app/icons/dismiss.svg) on a small card button, its middle that of
#     the band's row within 2 px (the logged "Message band close at").
#   - Another design clears the band (mitcad#1174): the error shown, New
#     (Ctrl+N) empties the band and shows only the new design's hint; the
#     block opened (Ctrl+O) and its error shown, Open of a design without
#     failures leaves the band empty, without a message or a stub.
#   Docked:
#   - The error on the status line; the status bar's history button opens
#     the same history, whose error row selects Fillet2.
#   - The error again, then New: the status line and the band cleared.
# New and Open put another design into the same window here (Preferences >
# General, open in the current window): by default each design has a
# document window of its own (mitcad#1172), whose band is its own.
#   With a folder given: pictures of the error row with the pointer on its
#   close button, message-band-light.png and, after one more start in the
#   dark theme with the same checks, message-band-dark.png. That start's
#   settings file is written afresh (Open in the current window and the
#   Theme preference Dark), and its log must say the dark theme was taken
#   (mitcad#2196).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-message-band-test.sh [pictures-folder]

source "$(dirname "$0")/ui-test-lib.sh"

SHOTS=${1:-}
[ -z "$SHOTS" ] || mkdir -p "$SHOTS"

# New and Open replace the design, as these steps expect (mitcad#1172).
ui_open_in_current_window

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-message-band.XXXXXX") || exit 2
FILE=$WORK/block.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# Sketch1 (F1) 30 x 20, Extrude1 (F2) 10 up; Fillet1 (F3) r 1 on a
# vertical edge; Fillet2 (F4) r 50 fails.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"], "radius": 1}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side(c3[c2,c4])|F2:side(c4[c3,c1])}"], "radius": 50}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
# The same block without the fillets: a design that opens without a
# message (mitcad#1174).
GOOD=$WORK/plain.mitcad
cat > "$WORK/plain.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/plain.json" --save "$GOOD" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since_mark: the log's lines since the mark.
since_mark() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# expect_line regex description [seconds]: a line since the mark matches
# the extended regular expression; LINE is the last one.
expect_line() {
  local i
  for i in $(seq 1 $((${3:-6} * 5))); do
    LINE=$(since_mark | grep -E -- "$1" | tail -1)
    [ -n "$LINE" ] && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: no line since the mark matches '$1'"
}

# not_since regex description: no line since the mark matches.
not_since() {
  if since_mark | grep -qE -- "$1"; then
    ui_fail "$2: '$(since_mark | grep -E -- "$1" | head -1)'"
  fi
  echo "ok   $2"
}

# row_text regex: the text of the last history row line matching it,
# without its place (what ui_click_logged takes).
row_text() {
  since_mark | grep -E -- "^Message history row [0-9]+: $1" | tail -1 | sed 's/ at [0-9]*,[0-9]*$//'
}

# row_number regex: the row's number in the history (1: the newest).
row_number() {
  since_mark | grep -E -- "^Message history row [0-9]+: $1" | tail -1 | sed 's/^Message history row \([0-9]*\):.*/\1/'
}

# select_from_history description: the history open (since the mark), a
# click on Fillet2's error row selects Fillet2 and closes it, without its
# error said again.
select_from_history() {
  local error
  expect_line "^Message history: [0-9]+ entries$" "$1: the history opened"
  expect_line "^Message history row [0-9]+: error Fillet2: .* at [0-9]+,[0-9]+$" "$1: Fillet2's error is in it"
  error=$(row_text "error Fillet2: ")
  ui_mark
  ui_step "click Fillet2's error"          ui_click_logged "$error"
  ui_expect_new "Message history: selected F4" "$1: the row is about Fillet2"
  ui_expect_new "Revealed Fillet2" "$1: Fillet2 selected"
  ui_expect_new "Message history: closed" "$1: the history closed"
  ui_sync
  not_since "^Message band: error Fillet2" "$1: the error is not said again"
}

# check_close description: the newest close button place line (mitcad#2182)
# shows the shared close mark (app/icons/dismiss.svg) at the rows' icon
# size on a small card button, its middle that of the band's row (2 px).
check_close() {
  local line y middle icon side wide tall dy
  line=$(grep -E "^Message band close at " "$UI_LOG" | tail -1)
  read -r _ y middle icon side wide tall <<< "$(sed -nE \
    's/^Message band close at ([0-9-]+),([0-9-]+), row middle ([0-9-]+), icon ([a-z-]+) ([0-9]+) px in ([0-9]+)x([0-9]+)$/\1 \2 \3 \4 \5 \6 \7/p' \
    <<< "$line")"
  [ -n "$tall" ] || ui_fail "$1: the close button's place: '$line'"
  [ "$icon" = dismiss ] || ui_fail "$1: the close button is not the shared close mark: '$line'"
  [ "$side" -ge 16 ] && [ "$wide" -ge 24 ] && [ "$tall" -ge 24 ] ||
    ui_fail "$1: the close button is smaller than a small card button: '$line'"
  echo "ok   $1: the close button is the shared close mark, $side px in ${wide}x$tall"
  dy=$((y - middle))
  [ "${dy#-}" -le 2 ] || ui_fail "$1: the close button is $dy px off the row's middle: '$line'"
  echo "ok   $1: the close button in the middle of the row ($dy px)"
}

ui_start_display
# Not in the Docked twin, whose pass uses nothing these steps leave (mitcad#7779).
if ui_layout_pass floating; then
  ui_start_app --open "$FILE" --chrome=floating --no-native-dialogs
  ui_step "fit (F6)"                         ui_key F6
  ui_expect_log "Failed features: Fillet2: " "Fillet2 failed"
  ui_expect_log "Failures button at" "the failures summary is placed"

  echo "--- Floating: an error in the band above the timeline stays until it is closed"
  ui_mark
  ui_step "click the failures summary"       ui_click_logged "Failures button"
  ui_expect_new "Revealed Fillet2" "the summary went to Fillet2"
  expect_line "^Message band full: error Fillet2: " "the band shows Fillet2's error"
  # The band was placed when Fillet2's error first showed on opening, before
  # the mark, and a placement is logged only when it changes: the newest
  # placement in the whole log.
  LINE=$(grep -E "^Message band placed: " "$UI_LOG" | tail -1)
  grep -q "^Message band placed: full " <<< "$LINE" || ui_fail "the band is placed: '$LINE'"
  echo "ok   the band is placed"
  read -r BX BY BW BH ROW TX TY TW TH <<< "$(sed -E \
  's/.*: full ([0-9-]+),([0-9-]+) ([0-9]+)x([0-9]+), row ([0-9]+), timeline ([0-9-]+),([0-9-]+) ([0-9]+)x([0-9]+)$/\1 \2 \3 \4 \5 \6 \7 \8 \9/' \
  <<< "$LINE")"
  [ -n "$TH" ] || ui_fail "the band's place: '$LINE'"
  [ "$BX" = "$TX" ] && [ "$BW" = "$TW" ] || ui_fail "the band is not as wide as the timeline: '$LINE'"
  echo "ok   as wide as the timeline ($BW px)"
  [ $((BY + BH)) -le "$TY" ] || ui_fail "the band is not above the timeline: '$LINE'"
  [ "$ROW" -ge "$TH" ] || ui_fail "the band's row is lower than the timeline: '$LINE'"
  echo "ok   right above the timeline, its row $ROW px (the timeline $TH px)"
  ui_sync
  CARDS=$(grep "^Floating cards: " "$UI_LOG" | tail -1)
  read -r CY CH <<< "$(sed -nE 's/.*; browserDock [0-9-]+,([0-9-]+) [0-9]+x([0-9]+).*/\1 \2/p' <<< "$CARDS")"
  [ -n "$CH" ] || ui_fail "the Browser's card is not in '$CARDS'"
  [ $((CY + CH)) -le "$BY" ] || ui_fail "the Browser's card reaches into the band: $CY + $CH > $BY"
  echo "ok   the Browser's card ends above the band"
  ui_expect_log "Message band close at" "the close button is placed"
  check_close "light theme"
  if [ -n "$SHOTS" ]; then
    # The pointer on the close button: the picture shows its hover tint.
    xdotool mousemove $(ui_logged_at "Message band close")
    ui_sync
    ui_capture "$SHOTS/message-band-light.png"
    echo "ok   picture $SHOTS/message-band-light.png"
  fi
  sleep 8
  ui_sync
  not_since "^Message band stub: " "the error is still shown 8 s later"
  ui_mark
  ui_step "close the message (x)"            ui_click_logged "Message band close"
  expect_line "^Message band stub: error Fillet2: .* \(closed\)$" "closed: the stub of the error"
  expect_line "^Message band placed: stub " "the stub is placed"
  grep -q "^Message band placed: stub .*, row $ROW, timeline $TX,$TY ${TW}x$TH$" <<< "$LINE" ||
    ui_fail "the stub does not keep the band's row: '$LINE'"
  echo "ok   the stub keeps the band's row: the cards above do not move"

  echo "--- The next command closes an error"
  ui_mark
  ui_step "click the failures summary"       ui_click_logged "Failures button"
  expect_line "^Message band full: error Fillet2: " "the error shown again"
  ui_step "clear the selection (Esc)"        ui_key Escape
  ui_mark
  ui_step "extrude (E)"                      ui_key e
  ui_expect_new "Command Extrude started" "Extrude started"
  expect_line "^Message band stub: error Fillet2: .* \(next command\)$" "the next command closed the error"

  echo "--- A hint fades after about 6 s and frees the band's row (mitcad#3203)"
  ui_mark
  ui_step "cancel (Esc)"                     ui_key Escape
  ui_expect_new "Command Extrude cancelled" "Extrude cancelled"
  expect_line "^Message band full: hint Command canceled\.$" "the hint in the band"
  SHOWN=$SECONDS
  sleep 3
  ui_sync
  not_since "^Message band (stub|freed): " "the hint is still shown 3 s later"
  # The navigation bar above the band's row while the hint shows.
  CARDS=$(grep "^Floating cards: " "$UI_LOG" | tail -1)
  grep -q "; messageBandCard " <<< "$CARDS" || ui_fail "the band is not among the cards: '$CARDS'"
  read -r NY1 NH1 <<< "$(sed -nE 's/.*; navigationBar [0-9-]+,([0-9-]+) [0-9]+x([0-9]+).*/\1 \2/p' <<< "$CARDS")"
  [ -n "$NH1" ] || ui_fail "the navigation bar is not in '$CARDS'"
  ui_mark
  expect_line "^Message band freed: hint Command canceled\. \(faded\)$" "the hint faded and left no stub" 12
  FADED=$((SECONDS - SHOWN))
  [ "$FADED" -ge 4 ] && [ "$FADED" -le 10 ] || ui_fail "the hint faded after $FADED s, not about 6 s"
  echo "ok   faded after about $FADED s"
  not_since "^Message band stub: " "no stub of the hint"
  # The band's card and its row gone (the cards placed again without them);
  # the navigation bar down in their room, still above the timeline.
  for _ in $(seq 1 30); do
    LINE=$(grep "^Floating cards: " "$UI_LOG" | tail -1)
    grep -qF "; messageBandCard " <<< "$LINE" || break
    sleep 0.2
  done
  if grep -qE "; messageBand(Card|Row) " <<< "$LINE"; then
    ui_fail "the band still keeps its row: '$LINE'"
  fi
  echo "ok   the band's card and row are gone"
  read -r NY2 NH2 <<< "$(sed -nE 's/.*; navigationBar [0-9-]+,([0-9-]+) [0-9]+x([0-9]+).*/\1 \2/p' <<< "$LINE")"
  [ -n "$NH2" ] || ui_fail "the navigation bar is not in '$LINE'"
  [ "$NY2" -gt "$NY1" ] || ui_fail "the navigation bar did not move down: $NY1 -> $NY2"
  [ $((NY2 + NH2)) -le "$TY" ] || ui_fail "the navigation bar reaches into the timeline: $NY2 + $NH2 > $TY"
  echo "ok   the navigation bar moved down by $((NY2 - NY1)) px into the band's row"

  echo "--- The history from View > Message History: newest first; a feature's row selects it"
  ui_mark
  ui_step "Message History (search)"         ui_command "Message History"
  ui_expect_new "Message history opened from the menu" "the history opened without the band"
  expect_line "^Message history row 1: hint Command canceled\. at " "the newest message is row 1"
  expect_line "^Message history row [0-9]+: error Fillet2: " "Fillet2's error is in it"
  [ "$(row_number "error Fillet2: ")" -gt 1 ] || ui_fail "the error is not below the newer hint"
  echo "ok   the error below the newer hint"
  select_from_history "Floating"
  ui_mark
  ui_step "Message History (search)"         ui_command "Message History"
  ui_expect_new "Message history: " "the history opened again"
  ui_step "close it (Esc)"                   ui_key Escape
  ui_expect_new "Message history: closed" "Esc closed it"

  echo "--- Another design clears the band (mitcad#1174)"
  ui_mark
  ui_step "click the failures summary"       ui_click_logged "Failures button"
  expect_line "^Message band full: error Fillet2: " "the error shown again"
  ui_mark
  ui_step "new design (Ctrl+N)"              ui_key ctrl+n
  ui_expect_new "New document" "a new design"
  expect_line "^Message band cleared \(another design\)$" "New cleared the band"
  expect_line "^Message band full: hint Create a sketch to start modeling" "the new design's own hint only"
  not_since "^Message band (full|stub): error " "no error of the previous design"
  ui_mark
  ui_step "open (Ctrl+O)"                    ui_key ctrl+o
  ui_type_path "Open" "$FILE"
  ui_focus_main
  ui_expect_new "Opened $FILE" "the block opened through the dialog" 20
  ui_expect_new "Failures button at" "the failures summary is placed"
  ui_mark
  ui_step "click the failures summary"       ui_click_logged "Failures button"
  expect_line "^Message band full: error Fillet2: " "the block's error in the band"
  ui_mark
  ui_step "open (Ctrl+O)"                    ui_key ctrl+o
  ui_type_path "Open" "$GOOD"
  ui_focus_main
  ui_expect_new "Opened $GOOD" "a design without failures opened" 20
  expect_line "^Message band cleared \(another design\)$" "Open cleared the band"
  ui_sync
  not_since "^Message band (full|stub): " "the band empty: no message, no stub"
  ui_stop_app
fi

echo "--- Docked: the status bar's history button"
if ui_layout_part docked; then
  ui_start_app --open "$FILE" --chrome=docked
  ui_expect_log "Failures button at" "the failures summary is placed"
  ui_expect_log "Message history button at" "the history button is in the status bar"
  ui_mark
  ui_step "click the failures summary"       ui_click_logged "Failures button"
  ui_expect_new "Status error: Fillet2: " "the status line says it as an error"
  expect_line "^Message band: error Fillet2: " "the message is recorded"
  ui_step "clear the selection (Esc)"        ui_key Escape
  ui_mark
  ui_step "click the history button"         ui_click_logged "Message history button"
  select_from_history "Docked"
  echo "--- Docked: another design clears the status line (mitcad#1174)"
  ui_mark
  ui_step "click the failures summary"       ui_click_logged "Failures button"
  ui_expect_new "Status error: Fillet2: " "the error on the status line"
  ui_mark
  ui_step "new design (Ctrl+N)"              ui_key ctrl+n
  ui_expect_new "New document" "a new design"
  expect_line "^Status line cleared \(another design\)$" "New cleared the status line"
  expect_line "^Message band cleared \(another design\)$" "and the message band's message"
  not_since "^Status error: " "no error on the status line"
fi

if [ -n "$SHOTS" ] && ui_layout_pass floating; then
  echo "--- The error row in the dark theme (mitcad#2182, the pictures)"
  ui_stop_app
  # The settings of the first start again, with the Theme preference Dark:
  # written afresh, not appended to the file the runs before saved, so the
  # start does not depend on how a repeated [appearance] group is read
  # (mitcad#2196); the log (begun afresh by the start) then says the theme
  # was taken.
  printf '[appearance]\ntheme=dark\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_open_in_current_window
  ui_start_app --open "$FILE" --chrome=floating --no-native-dialogs
  ui_expect_log "Theme: dark (preference" "the dark theme is taken"
  ui_expect_log "Failures button at" "the failures summary is placed"
  ui_mark
  ui_step "click the failures summary"     ui_click_logged "Failures button"
  expect_line "^Message band full: error Fillet2: " "the band shows Fillet2's error"
  # Its place is logged only when it changes: the band, and its close
  # button, showed Fillet2's error on opening, before the mark, and the
  # click leaves the button where it was. The whole log, begun by this
  # start, as for the light picture.
  ui_expect_log "Message band close at" "the close button is placed"
  ui_sync
  check_close "dark theme"
  xdotool mousemove $(ui_logged_at "Message band close")
  ui_sync
  ui_capture "$SHOTS/message-band-dark.png"
  echo "ok   picture $SHOTS/message-band-dark.png"
fi

ui_finish "UI message band test"
