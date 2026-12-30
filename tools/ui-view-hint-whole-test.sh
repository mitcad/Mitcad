#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/ViewHintPlace.hpp app/framework/FloatingLayout.cpp app/OcctViewerCubePlace.cpp
# check-all sources: app/commands/MountCommands.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-scripts/view-hint-whole.mitcad-ui tools/ui-scripts/place-on-ground.json
# check-all sources: tools/ui-scripts/place-on-ground-bin.json
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# Place Component's view hint (the prompt band over the view) through the
# real UI (mitcad#5568), the input script
# tools/ui-scripts/view-hint-whole.mitcad-ui, with a library of one
# synthetic bin made here (mitcad-cli, as tools/ui-place-on-ground-test.sh
# makes it) fetched from a local git repository, in the Floating and the
# Docked layout:
#   - in a wide window (1900 x 1000) the hint's whole sentence on one line
#     ("View hint at x,y WxH, 1 line");
#   - in the wide and in a narrow window (1000 x 720) its rectangle meets
#     none of the cards floating over the view (the last "Floating cards:"
#     line), nor the orientation cube's corner ("Orientation cube place:
#     ... shown at") nor its Home button ("View home at", its size from
#     "Orientation cube corner ... home WxH");
#   - the message band names Place On as the panel shows it and says what
#     to do (the input script);
#   - Place On takes the picks with the accent fill and says Selecting…,
#     its row not cut, in both windows (the input script; mitcad#5732,
#     mitcad#5767); a third run in the Docked layout in the dark theme
#     (MITCAD_TEST_COLOR_SCHEME=dark at start) checks it and the hint there.
#
# Runs headless on Xvfb (see ui-test-lib.sh), on a screen of 2000 x 1100.
# Usage: tools/ui-view-hint-whole-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
UI_SCREEN_WIDTH=2000
UI_SCREEN_HEIGHT=1100
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-view-hint-whole.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-ground
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the bin with its form and foot frame, tagged and fetched.
"$cli" library init "$lib" --id test-ground --name "Test ground" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/place-on-ground-bin.json" --save "$work/bin.mitcad" \
  > "$work/bin.log" 2>&1 || { cat "$work/bin.log"; ui_fail 'mitcad-cli: the bin'; }
"$cli" library add "$lib" "$work/bin.mitcad" --id bin --name Bin --designation Bin --category bins \
  > /dev/null || ui_fail 'library add bin'
g "$lib" add -A
g "$lib" commit -q -m 'Test design'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
"$cli" run "$here/ui-scripts/place-on-ground.json" --save "$work/empty.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

# overlaps AX AY AW AH BX BY BW BH: the two rectangles share pixels.
overlaps() {
  (($1 < $5 + $7 && $5 < $1 + $3 && $2 < $6 + $8 && $6 < $2 + $4))
}

# check_at STEP NAME WIDE: the hint as the log has it when the driver
# reached its step "sleep STEP" (the window settled), against the cards
# and the cube's corner logged by then; WIDE "wide": on one line too.
check_at() {
  local step=$1 name=$2 wide=$3 end hint hx hy hw hh lines entry rect cx cy cw ch cube home size mx my sw sh
  end=$(grep -n "^TestDriver: line [0-9]*: sleep $step\$" "$UI_LOG" | head -1 | cut -d: -f1)
  [ -n "$end" ] || ui_fail "$name: the driver did not reach its checkpoint (sleep $step)"
  head -n "$end" "$UI_LOG" > "$work/state.log"
  hint=$(grep -oE '^View hint at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+, [0-9]+ lines?$' "$work/state.log" | tail -1)
  [ -n "$hint" ] || ui_fail "$name: no place of the view hint logged"
  read -r hx hy hw hh lines <<< "$(sed -E 's/^View hint at (-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+), ([0-9]+) lines?$/\1 \2 \3 \4 \5/' <<< "$hint")"
  if [ "$wide" = wide ]; then
    [ "$lines" = 1 ] || ui_fail "$name: the hint on $lines lines in a wide window, not whole on one ($hint)"
    echo "ok   $name: the hint whole on one line ($hint)"
  else
    echo "ok   $name: the hint on $lines line(s), whole ($hint)"
  fi
  # The cards over the view (Floating): "name x,y wxh" after the header.
  local cards
  cards=$(grep '^Floating cards: ' "$work/state.log" | tail -1)
  if [ -n "$cards" ]; then
    while IFS= read -r entry; do
      rect=$(grep -oE '[-0-9]+,[-0-9]+ [0-9]+x[0-9]+$' <<< "$entry")
      [ -n "$rect" ] || continue
      read -r cx cy cw ch <<< "$(sed -E 's/^(-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+)$/\1 \2 \3 \4/' <<< "$rect")"
      ! overlaps "$hx" "$hy" "$hw" "$hh" "$cx" "$cy" "$cw" "$ch" ||
        ui_fail "$name: the hint ($hint) covers the card$entry"
    done <<< "$(sed 's/^[^;]*;//' <<< "$cards" | tr ';' '\n')"
    echo "ok   $name: the hint under no card"
  fi
  # The orientation cube's corner and its Home button.
  cube=$(grep -oE '^Orientation cube place: .* shown at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+' "$work/state.log" | tail -1 |
    sed -E 's/.* shown at (-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+)$/\1 \2 \3 \4/')
  [ -n "$cube" ] || ui_fail "$name: no place of the orientation cube logged"
  read -r cx cy cw ch <<< "$cube"
  ! overlaps "$hx" "$hy" "$hw" "$hh" "$cx" "$cy" "$cw" "$ch" ||
    ui_fail "$name: the hint ($hint) over the orientation cube's corner ($cube)"
  home=$(grep -oE '^View home at -?[0-9]+,-?[0-9]+$' "$work/state.log" | tail -1 | sed -E 's/^View home at (-?[0-9]+),(-?[0-9]+)$/\1 \2/')
  size=$(grep -oE '^Orientation cube corner .*; home [0-9]+x[0-9]+' "$work/state.log" | tail -1 |
    sed -E 's/.*; home ([0-9]+)x([0-9]+)$/\1 \2/')
  [ -n "$home" ] && [ -n "$size" ] || ui_fail "$name: no place ($home) or size ($size) of the Home button logged"
  read -r mx my <<< "$home"
  read -r sw sh <<< "$size"
  ! overlaps "$hx" "$hy" "$hw" "$hh" $((mx - sw / 2)) $((my - sh / 2)) "$sw" "$sh" ||
    ui_fail "$name: the hint ($hint) over the Home button (middle $home, ${sw}x$sh)"
  echo "ok   $name: the hint clear of the orientation cube and its Home button"
}

# run LAYOUT OPTIONS...: the input script in one layout, then its checks.
run() {
  local layout=$1
  shift
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work
  export MITCAD_TEST_INPUT=$here/ui-scripts/view-hint-whole.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/empty.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -60 "$UI_LOG" >&2; ui_fail "$layout: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$layout: the input script ran to its end"
  if [ "${MITCAD_TEST_COLOR_SCHEME:-}" = dark ]; then
    ui_expect_log 'Colour scheme in effect: dark' "$layout: the dark theme in effect"
  fi
  check_at 301 "$layout, wide" wide
  check_at 302 "$layout, narrow" narrow
}

ui_start_display
unset MITCAD_TEST_COLOR_SCHEME
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run Floating --chrome=floating
fi
if ui_layout_part docked; then
  run Docked
fi
# Place On's accent fill in the dark theme (mitcad#5767), the scheme asked
# for at start: MitCad's own palette where the platform keeps its own.
export MITCAD_TEST_COLOR_SCHEME=dark
if ui_layout_part docked; then
  run Docked-dark
  unset MITCAD_TEST_COLOR_SCHEME
fi
ui_finish 'UI view hint whole'
