#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/ShortcutBindings.hpp app/framework/CommandRegistry.cpp
# check-all sources: app/view/ShortcutOverview.cpp app/view/ViewController.cpp app/build/ListPages.cpp
# check-all sources: app/printing/PaperPrint.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/shortcut-sequences.mitcad-ui tools/ui-scripts/shortcut-sequences.json
# check-all sources: tools/ui-scripts/shortcut-sequences-driver.mitcad-ui app/framework/SettingsTransfer.cpp
# check-all sources: app/framework/ShortcutSequenceWait.cpp tools/ui-scripts/shortcut-sequences-wait.mitcad-ui app/framework/KeyPosition.cpp
# check-all sources: app/framework/TypedTextLog.cpp tools/ui-scripts/key-layout-system.mitcad-ui app/platform/unix/KeyboardLayoutXkb.cpp
# Key sequences in Keyboard Shortcuts and the Keyboard and Mouse Overview's
# cheat sheet (mitcad#2095) through the real UI, the shared input script
# tools/ui-scripts/shortcut-sequences.mitcad-ui (also run by
# tools/ui-windows-shortcut-sequences-test.ps1 and
# tools/ui-macos-shortcut-sequences-test.sh): G, L recorded for a command
# (ended by the pause, kept by Enter, the old key kept by Esc) and saved; G
# alone starts nothing in the 3D view, G then L starts the command; the
# overview's Save as PDF… writes the file it offers and Print… prints the
# same pages to MITCAD_TEST_PRINT_PDF's file; E, X, C for another command
# makes OK say that E (Extrude) is its start, with its row selected.
# mitcad#2096: the Command column's room at the default and the smallest
# size, the overview's and the cheat sheet's captions as the toolbar shows
# them, and the driver dropping a started sequence at a `type` step and in
# another window (tools/ui-scripts/shortcut-sequences-driver.mitcad-ui).
# mitcad#2900: G, R and G, R, R saved for the sketch's 2-Point Rectangle
# and 2-Point Rounded Rectangle; after a restart, in a sketch, the pause
# after G, R starts only the first, the third R only the second, and a text
# field, another window or leaving the sketch gives started keys up
# (tools/ui-scripts/shortcut-sequences-wait.mitcad-ui); D (Sketch Dimension)
# and D, F (Sketch Fillet) the same way (mitcad#6711). mitcad#5001: with a
# Russian keyboard layout (key-russian: the Cyrillic letters with the
# native codes of the Latin places) the same keys at their places, L (Line)
# at its place, and a text field types the layout's letter; then the same
# with the display's real Russian and Ukrainian XKB layouts and keys typed
# through XTest (ui_keyboard_layout), with the key log's record of the
# native codes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shortcut-sequences-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-shortcut-sequences.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-sequences.mitcad-ui
export MITCAD_TEST_PRINT_PDF=$work/printed.pdf
"$cli" run "$here/ui-scripts/shortcut-sequences.json" --save "$work/sequences.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sequences.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Shortcut sequences driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# The Command column's room (mitcad#2096): at least what its longest name
# needs, at the default size and at the smallest.
columns=$(grep -o 'Keyboard Shortcuts columns: Command [0-9]* (needs [0-9]*), .*' "$UI_LOG")
[ "$(printf '%s\n' "$columns" | grep -c .)" -ge 2 ] || ui_fail "Keyboard Shortcuts logged no columns at both sizes"
printf '%s\n' "$columns" | awk '{ gsub(/[(),]/, " "); if ($5 + 0 < $7 + 0) bad = bad $0 "\n" } END { printf "%s", bad }' |
  grep . && ui_fail "the Command column is narrower than its longest name needs"
echo "ok   the Command column has the room its names need"
ui_expect_log 'Keyboard Shortcuts recording ended by Enter' 'Enter ends a recording and keeps G, L'
ui_expect_log 'Keyboard Shortcuts saved' 'G, L saved for Keyboard and Mouse Overview'
ui_expect_log 'is the start of E, X, C (Keyboard and Mouse Overview)' 'OK names the prefix clash in words'
pdf="$work/MitCad keyboard shortcuts.pdf"
ui_expect_log "Shortcut overview PDF written: $pdf (" 'Save as PDF… wrote the file it offered'
[ "$(head -c 5 "$pdf")" = "%PDF-" ] || ui_fail "$pdf is no PDF"
echo "ok   the cheat sheet is a PDF"
ui_expect_log "Printed Keyboard and Mouse Overview: " 'Print… printed the cheat sheet'
[ "$(head -c 5 "$work/printed.pdf")" = "%PDF-" ] || ui_fail "the printed cheat sheet is no PDF"
echo "ok   the printed cheat sheet is a PDF"
# The PDFs' text is read with poppler's pdftotext (poppler-utils,
# tools/dev-env/install-packages.sh); without it those checks are skipped.
pdf_text=0
command -v pdftotext > /dev/null && pdf_text=1
# The same rows on the same pages (mitcad#2096: they broke one row apart).
if [ "$pdf_text" = 1 ]; then
  diff <(pdftotext "$pdf" - | tr '\f' '#' | tr -s ' \n') <(pdftotext "$work/printed.pdf" - | tr '\f' '#' | tr -s ' \n') > /dev/null ||
    ui_fail "the saved and the printed cheat sheet break their pages apart"
  echo "ok   the saved and the printed cheat sheet have the same pages"
else
  echo "skip the cheat sheets' pages compared: no pdftotext (apt-get install poppler-utils)"
fi
# The overview's and the cheat sheet's captions name the tab and group as
# the toolbar shows them (mitcad#2096).
ui_expect_log 'Shortcut overview groups: ' 'the overview logs its group captions'
grep -q 'Shortcut overview groups: .*Solid › Create' "$UI_LOG" ||
  ui_fail "the overview has no Solid › Create caption"
grep -E 'Shortcut overview groups: .*[A-Z]{3,} / ' "$UI_LOG" && ui_fail "an overview caption is in the layout's capitals"
echo "ok   the overview's captions are as the toolbar shows them"
if [ "$pdf_text" = 1 ]; then
  pdftotext "$pdf" - | grep -q 'Solid › Create' || ui_fail "the cheat sheet has no Solid › Create caption"
  echo "ok   the cheat sheet's captions are as the toolbar shows them"
else
  echo "skip the cheat sheet's captions: no pdftotext (apt-get install poppler-utils)"
fi
ui_expect_log 'TestDriver: done' 'every step of the key sequences passed'

# The driver drops a started sequence at a `type` step and in another window
# (mitcad#2096), with G, L saved above.
export MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-sequences-driver.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/sequences.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver sequence steps timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
[ "$(grep -c '^TestDriver: key sequence so far: G$' "$UI_LOG")" = 2 ] || ui_fail "G did not start a sequence twice"
ui_expect_log 'TestDriver: key sequence dropped: G (typed text)' 'a type step drops a started sequence'
ui_expect_log 'TestDriver: key sequence dropped: G (another window)' 'a key in another window drops it'
ui_expect_log 'TestDriver: done' 'every step of the driver sequences passed'

# A two-key shortcut that starts a three-key one (mitcad#2900) and a one-key
# one that starts a two-key one (mitcad#6711), after a restart with G, R,
# G, R, R and D, F saved by the first run.
export MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-sequences-wait.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/sequences.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the waiting sequence steps timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Shortcut sequence after the pause: G, R' 'G, R and a pause start 2-Point Rectangle'
ui_expect_log 'Shortcut sequence: G, R, R' 'G, R, R starts 2-Point Rounded Rectangle'
ui_expect_log "Shortcut by the key's position: L" "a Russian layout's key at L's place starts Line"
ui_expect_log 'Shortcut sequence after the pause: D' 'D and a pause start Sketch Dimension'
ui_expect_log 'Shortcut sequence: D, F' 'D, F starts Sketch Fillet'
ui_expect_log 'TestDriver: done' 'every step of the waiting sequences passed'

# mitcad#5001 with the system's own layout data (key-layout,
# tools/ui-scripts/key-layout-system.mitcad-ui), the script that Windows and
# macOS run through their own input path: here the system's XKB data gives
# each key's place (the "us" layout) and the Russian or Ukrainian letter
# there, and the driver sends the key with those codes.
export MITCAD_TEST_INPUT=$here/ui-scripts/key-layout-system.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/sequences.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the system layout steps timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
grep -a '^Key layout ' "$UI_LOG" | sort -u | sed 's/^/record (Linux XKB data) /'
ui_expect_log 'Key layout ru: the place of G (native scan code 42, ' "the XKB data puts G's place at keycode 42"
ui_expect_log 'Key layout ua: the place of S (native scan code 39, ' "the Ukrainian layout's і is at S's place"
ui_expect_log 'TestDriver: done' 'every step of the system layout keys passed'

# mitcad#5001 on real keyboard layouts (Linux X11), with G, R and G, R, R
# saved above: the display's layout set to Russian, then Ukrainian
# (ui_keyboard_layout), and the keys typed at their places through XTest,
# so that Qt makes the events as from a person's keyboard (the driver's
# key-russian above imitates them). In Sketch1: G, R and a pause start only
# 2-Point Rectangle, G, R, R only 2-Point Rounded Rectangle, L's place Line
# once; S's place opens the command search, whose field then keeps the
# layout's letter (no shortcut runs); the key log (MITCAD_LOG_KEYS) records
# what Qt gives for the keys. No sync key while a sequence waits (it would
# be the sequence's next key). Last in the test: the layout stays.
no_new() {
  grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$2: '$1' in the log"
  echo "ok   $2"
}
real_layout_keys() { # layout, the keysym at S's place
  ui_keyboard_layout "$1" || return 0
  real_layouts=1
  ui_step "the pointer over the view" xdotool mousemove $(ui_view_at 50 85)
  ui_mark
  ui_key Cyrillic_pe Cyrillic_ka
  ui_expect_new 'Shortcut sequence waits for a third key: G, R' "real $1 layout: G, R waits for a third key"
  ui_expect_new 'Shortcut sequence after the pause: G, R' "real $1 layout: the pause ends G, R" 10
  ui_expect_new 'Sketch tool 2-Point Rectangle' "real $1 layout: G, R starts 2-Point Rectangle"
  no_new 'Sketch tool 2-Point Rounded Rectangle' "real $1 layout: G, R starts no 2-Point Rounded Rectangle"
  ui_step "Esc" ui_key Escape
  ui_expect_new 'Sketch tool ended: 2-Point Rectangle' "real $1 layout: Esc ends 2-Point Rectangle"
  ui_mark
  ui_step "G, R, R at their places" ui_key Cyrillic_pe Cyrillic_ka Cyrillic_ka
  ui_expect_new 'Shortcut sequence: G, R, R' "real $1 layout: G, R, R"
  ui_expect_new 'Sketch tool 2-Point Rounded Rectangle' "real $1 layout: G, R, R starts 2-Point Rounded Rectangle"
  sleep 1.5
  no_new 'Sketch tool 2-Point Rectangle' "real $1 layout: G, R, R starts no 2-Point Rectangle"
  no_new 'Shortcut sequence after the pause: ' "real $1 layout: no pause runs after G, R, R"
  ui_step "Esc" ui_key Escape
  ui_expect_new 'Sketch tool ended: 2-Point Rounded Rectangle' "real $1 layout: Esc ends 2-Point Rounded Rectangle"
  ui_mark
  ui_step "L's place" ui_key Cyrillic_de
  ui_expect_new 'Sketch tool Line' "real $1 layout: L's place starts Line"
  [ "$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c '^Sketch tool Line$')" = 1 ] ||
    ui_fail "real $1 layout: L's place did not start Line exactly once"
  ui_step "Esc" ui_key Escape
  ui_expect_new 'Sketch tool ended: Line' "real $1 layout: Esc ends Line"
  ui_mark
  ui_step "S's place" ui_key "$2"
  ui_expect_new 'Command search opened' "real $1 layout: S's place opens the command search"
  ui_mark
  ui_step "L's place in the search field" ui_key Cyrillic_de
  no_new 'Sketch tool Line' "real $1 layout: the search field's letter starts no Line"
  no_new "Shortcut by the key's position" "real $1 layout: the search field keeps its letter"
  ui_step "Esc" ui_key Escape
  ui_expect_new 'Command search closed' "real $1 layout: Esc closes the command search"
}
export MITCAD_LOG_KEYS=1
unset MITCAD_TEST_INPUT
ui_start_app --ui=qt --no-mcp --open "$work/sequences.mitcad"
ui_double_click_expect "Timeline Sketch1" "Editing sketch F1 (Sketch1)" "Sketch1 is edited for the real layouts"
real_layout_keys ru Cyrillic_yeru
real_layout_keys ua Ukrainian_i
if [ "${real_layouts:-0}" = 1 ]; then
  grep -a '^Key of another script: ' "$UI_LOG" | sort -u | sed 's/^/record (Linux X11) /'
  grep -qaE '^Key of another script: U\+041F .*native scan code 42,.* at the place of G$' "$UI_LOG" ||
    ui_fail "the key log has no native codes of G's place (П, XKB keycode 42)"
  echo "ok   the key log records the native codes of G's place"
fi
ui_finish 'UI Shortcut sequences'
