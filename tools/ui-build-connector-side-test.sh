#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/MainWindow.cpp
# check-all sources: core/model/src/build core/model-build core/model-api/src/build.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/build-connector-side.mitcad-ui tools/ui-scripts/build-connector-side.json
# check-all sources: tools/ui-scripts/build-connector-side-profile.json tools/ui-scripts/build-connector-side-bracket.json
# check-all sources: tools/ui-scripts/build-connector-side-library.json app/framework/KeyPosition.cpp
# check-all sources: app/framework/TypedTextLog.cpp app/framework/TestDriverModel.cpp
# check-all sources: app/framework/TestDriverViewShapes.cpp app/framework/TestDriverWidgets.cpp
# A connector's side and slot (mitcad#3654) through the real UI, the shared
# input script tools/ui-scripts/build-connector-side.mitcad-ui (also run by
# tools/ui-windows-build-connector-side-test.ps1 and
# tools/ui-macos-build-connector-side-test.sh), with a library of a
# synthetic BUILD profile, 20x40 with two slots on each long side, and a
# bracket with a side wall on one edge, made here (mitcad-cli; no
# supplier's files), fetched from a local git repository, and a design of
# two of the profiles meeting in an L: Connector previews the bracket by
# default on the first slot with its wall towards the side's middle; the
# panel's Flip and the F key over the view put the wall on the other edge
# and back; Tab steps Slot to slot 2, connected there; Each Slot connects
# one on each slot; the Flip command puts the flipped bracket back, turns it
# and puts it back again (mitcad#6326). mitcad#5001: then F's place with the
# display's real Russian XKB layout, typed through XTest
# (ui_keyboard_layout), reverses Flip as F does.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-connector-side-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-connector-side.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the profile's and the bracket's designs and the manifest,
# tagged and fetched.
"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null || ui_fail 'library init'
mkdir -p "$lib/profiles" "$lib/connectors"
"$cli" run "$here/ui-scripts/build-connector-side-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; }
"$cli" run "$here/ui-scripts/build-connector-side-bracket.json" --save "$lib/connectors/wall-bracket-test.mitcad" \
  > "$work/bracket.log" 2>&1 || { cat "$work/bracket.log"; ui_fail 'mitcad-cli: the bracket'; }
cp "$here/ui-scripts/build-connector-side-library.json" "$lib/mitcad-library.json"
g "$lib" add -A
g "$lib" commit -q -m 'Test parts'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'

# The design of the two profiles.
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-connector-side.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-connector-side.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-connector-side.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-connector-side.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'connector side driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ', slot 1 of 2 slot_x+_1, flip off, leans 0,1,0' 'the default: slot 1, the wall towards the middle'
ui_expect_log ', slot 1 of 2 slot_x+_1, flip on, leans 0,-1,0' 'Flip: the wall on the other edge'
ui_expect_log 'Connector: F reverses Flip' 'F over the view reverses Flip'
ui_expect_log "Connector: F reverses Flip (by the key's position)" "a Russian layout's key at F's place reverses Flip"
ui_expect_log 'Connector: Tab steps Slot' 'Tab steps Slot'
ui_expect_log ', flipped, slot 2' 'connected on slot 2, flipped'
ui_expect_log ', flipped, each slot (2)' 'one connected on each slot'
ui_expect_log 'TestDriver: done' 'Flip and Slot through the Connector panel, the Flip command turns the bracket and puts it back'

# mitcad#5001 on a real keyboard layout (Linux X11): the display's layout
# set to Russian (ui_keyboard_layout) and F's place typed through XTest, so
# that Qt makes the event as from a person's keyboard (the driver's
# key-layout above imitates one): the Cyrillic letter at F's place, with
# the pointer over the view, reverses Flip as F does and starts no Fillet
# (F's command), and the key log (MITCAD_LOG_KEYS) records its native codes.
# Last in the test: the layout stays for the rest of the display's life.
export MITCAD_LOG_KEYS=1
unset MITCAD_TEST_INPUT
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-connector-side.mitcad"
ui_mark
ui_step "Connector (command search)" ui_command "Connector"
ui_expect_new 'Command Connector started' 'real layout: Connector started' 30
ui_expect_new ', slot 1 of 2 slot_x+_1, flip off, leans 0,1,0' 'real layout: the default, not flipped' 30
ui_focus_main
ui_step "the pointer over the view" xdotool mousemove $(ui_view_at 4 90)
if ui_keyboard_layout ru; then
  ui_mark
  ui_step "the Russian letter at F's place" ui_key Cyrillic_a
  ui_expect_new "Connector: F reverses Flip (by the key's position)" "real Russian layout: F's place reverses Flip" 10
  ui_expect_new ', slot 1 of 2 slot_x+_1, flip on, leans 0,-1,0' 'real Russian layout: the wall on the other edge' 30
  grep -qF 'Command Fillet started' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "real Russian layout: F's place also started Fillet"
  echo "ok   real Russian layout: F's place starts no Fillet"
  grep -a '^Key of another script: ' "$UI_LOG" | sort -u | sed 's/^/record (Linux X11, ru) /'
  grep -qaE '^Key of another script: U\+0410 .*native scan code 41,.* at the place of F$' "$UI_LOG" ||
    ui_fail "the key log has no native codes of F's place (Russian А, XKB keycode 41)"
  echo "ok   real Russian layout: the key log records F's place"
  ui_step "Esc ends Connector" ui_key Escape
fi
ui_finish 'UI connector side and slot'
