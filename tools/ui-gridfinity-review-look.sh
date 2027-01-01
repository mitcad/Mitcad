#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The usability review's pictures on Linux (mitcad#2866, the Linux half of
# mitcad#2691's review): a one-off visual check, not a recurring test (its
# name is not ui-*-test.sh, so no check picks it up by itself; the UI tests
# tools/ui-gridfinity-review-pictures-<layout>-<width>-test.sh run it in the
# checks, each for its two variants with the test's log folder as <dir>,
# mitcad#5767). The Gridfinity designs
# of tools/libraries/gridfinity are built into a library of the look's own
# (tools/libraries/script_designs.py, once: kept in <dir>/library for the
# next run, or in the folder the picture test gives, GRIDFINITY_REVIEW_WORK,
# mitcad#7534), with an author and a web address (mitcad#5612), tagged and
# fetched, and the windows and panels that mitcad#2691 and mitcad#2778 added
# or changed are captured in the Floating and the Docked layout, in a narrow
# and a wide main window (and dialog), on the light and the dark theme (Qt's
# GTK platform theme, MITCAD_TEST_COLOR_SCHEME), each as
#   <dir>/<window>-<layout>-<width>-<theme>.png
# with <layout> floating or docked, <width> narrow or wide, <theme> light or
# dark, and <window> one of
#   insert-from-library   Insert from Library on the Gridfinity Bin, without
#                         its options (mitcad#6923: they are Place
#                         Component's); the
#                         tiles of the bin, the lidded bin, the baseplate and
#                         the drawer baseplate with their thumbnails, the
#                         carry case's with the placeholder of a design
#                         without one
#   insert-from-library-lower  the same scrolled to the details' end: the
#                         Linked or Copy choice (mitcad#5688)
#   placing-card          Place Component's card with the bin's options
#                         (mitcad#2778, the form's place 2), the whole main
#                         window
#   placing-card-base     the same, the card scrolled to the end of the
#                         Base section (the Size section's last rows and
#                         the Base section, mitcad#5688)
#   placing-card-walls    the same, scrolled to the end of the Walls
#                         section (the Base and Walls rows)
#   placing-card-interior  the same, scrolled to the end of the Interior
#                         section
#   edit-options-card     Edit Options as a tool card, opened by the
#                         Browser's gear on the bin dropped in at the origin
#                         (the form's place 3), the whole main window
#   edit-options-card-base, edit-options-card-walls,
#   edit-options-card-interior  the same, scrolled as Place Component's
#   configuration-panel   the Baseplate design opened: the Configuration
#                         panel with its form (the form's place 4), the whole
#                         main window
#   edit-parameters       Edit Parameters' User Parameters tab of the
#                         Baseplate: the groups and the parameters' new
#                         fields
#   edit-parameters-selected  the same with the parameter Depth's row
#                         selected by a click, the table focused: the
#                         selected row's band (mitcad#5852)
#   edit-parameters-default  the User Parameters tab at the dialog's default
#                         size, 1200 x 530 as it opens, before the look's
#                         resize (mitcad#5896: the width the columns are
#                         fitted for, which mitcad#5632's review judges), in
#                         the narrow variants only: the same in both widths
#   edit-parameters-form  its Form tab (the form's place 1)
#   form-properties       Form Properties of the parameter Width, in the
#                         narrow variants only: the dialog has a size of its
#                         own, the same in both (mitcad#5612)
#   insert-from-library-tiles  Insert from Library's Gridfinity tiles while
#                         a picture is still being read (mitcad#5850), in the
#                         Floating layout's wide variants only: the drawer
#                         baseplate's picture held by the look
#                         (MITCAD_TEST_HOLD_PICTURES), so that its tile shows
#                         the loading square beside the carry case's tile
#                         without a picture and the bin's and baseplate's
#                         with theirs
#   lidded-<what>         the Gridfinity Lidded Bin alone in the view
#                         (mitcad#7933), its bin blue and its lid orange, in
#                         floating-wide-light only: closed (with a label's
#                         place), open, printing, stackable (a bin on its
#                         lid), neighbors (four on neighboring cells, one
#                         lid open against the bin behind it), latch and
#                         hinge (close), and cut across: latch-section (the
#                         catch over the lid's bar, the spring under it),
#                         hinge-section and hinge-open-section (the lid's
#                         pin in a knuckle of the bin)
# (tools/ui-scripts/gridfinity-review-library.mitcad-ui,
# gridfinity-review-design.mitcad-ui, gridfinity-review-tiles.mitcad-ui and
# gridfinity-review-lidded.mitcad-ui drive the app; their logs as
# <dir>/<library|design|tiles|lidded>-<layout>-<width>-<theme>.log.) The look
# has no tile of a whole library to get: Insert from Library lists only
# components (mitcad#4070) and the grid has no such tiles (mitcad#5879).
# The dialogs'
# pictures (insert-from-library, edit-parameters, form-properties) are of
# the dialog's widgets: the hidden display has no window manager to draw
# title bars, so <dir>/dialog-titles.txt names each picture's window by its
# title ("form-properties-docked-narrow-dark.png: Form Properties of
# Width"), from the test driver's log of each picture (mitcad#5577).
#
# The widths (mitcad#5612): the narrow main window is 900 x 700, the wide
# one 1800 x 1100; the Docked layout's Command panel is as wide as it opens
# (300 px) in the narrow window and 480 px in the wide one (its remembered
# width, commandPanel/dockWidth), so that the wide Docked variant shows a
# wide Docked card. The dialogs are asked for 560 x 600 (narrow: they keep
# their least size where it is larger) and 1600 x 1000 (wide).
#
# A picture taken after a scroll that did not change it (the form was in
# sight whole: a wide window's card) is moved to <dir>/same/ and named in
# <dir>/same-pictures.txt with the picture it repeats, so that the review
# has no copies (mitcad#5612); the wide variants' Form Properties pictures
# go there too.
#
# Each variant has a settings folder of its own (mitcad#6162): the
# Parameters window reopens at the size it was closed at, after a restart
# too (mitcad#6043), so with shared settings only the first variant's would
# open at its default size.
#
# The thumbnails (mitcad#5577, mitcad#5612): the look has no render worker
# for the library's studio pictures, so each design but the carry case is
# opened once, all in one start of MitCad
# (tools/ui-scripts/gridfinity-review-thumbnail.mitcad-ui, its log
# <dir>/thumbnail-designs.log), and
# Publish to Library's preview of it saved (the bodies alone, fitted, on a
# transparent background, without the view's cube, grid, origin and
# construction planes) and made the library's picture
# (tools/libraries/view_preview.py, over the tiles' background); the carry
# case is left without one, so that Insert from Library shows a design
# without a thumbnail beside those with one. A library an earlier run left
# with other thumbnails, or without an author, gets them as its next
# version (v1.<n>.0).
#
# What to look for in the lidded bin's pictures: the hinge's knuckles inside
# the bin's back line, by turns the bin's and the lid's, with a gap all
# round the pin and beside each knuckle; the latch's catch over the lid's
# bar with a gap under it, and free room behind its spring; the open lid
# past upright; the lid upright for printing with nothing that hangs free;
# the bin on the stackable lid standing in its rim, clear of the hinge and
# the latch; and a gap between all neighbors.
#
# What to look for: a fresh reviewer who did not build the windows judges
# each picture against docs/ui-conventions.md (does it look good and
# balanced; does a first-time user see what to do; are the texts, the
# fields' widths, the sections and the buttons as the conventions say; is
# anything cut off in the narrow window; does the dark theme read well).
# The run fails where a form's layout log has a label elided or a value
# cut (mitcad#5610), in any window of any variant, and where a row of the
# bin's form is stacked (its label above its control) on the wide Docked
# Place Component or Edit Options card (mitcad#6341), but Preset on Edit
# Options, whose longest choice has no room there (mitcad#6592).
#
# Runs headless on Xvfb (see ui-test-lib.sh), a screen of 1920 x 1200.
# Usage: tools/ui-gridfinity-review-look.sh <dir>
# (REVIEW_VARIANTS="floating-narrow-light ..." takes only those variants.)
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=${UI_SCREEN_WIDTH:-1920} UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-1200}
. "$here/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-gridfinity-review-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$DIR"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
# The library and its cache: in <dir>, or in the folder the picture tests give.
WORK=${GRIDFINITY_REVIEW_WORK:-$DIR}
export MITCAD_LIBRARIES_DIR=$WORK/cache
export GIT_CONFIG_NOSYSTEM=1 PYTHONDONTWRITEBYTECODE=1
lib=$WORK/library
# The review library's author and web address (mitcad#5612: without them
# Insert from Library's attribution read "by unknown authors").
author="MitCad developers"
homepage=https://mitcad.org/
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
# The driver's tick 20 ms (mitcad#5989): it takes one step a tick, and at
# 100 ms the look's 18 starts of some 150 steps each spent about two
# minutes of the check on the ticks alone; its steps wait for the states
# they need (wait-log, wait-idle, the driver's settle after input), not
# for the tick.
export MITCAD_TEST_STEP_MS=20 MITCAD_TEST_WORK=$DIR REVIEW_SHOTS=$DIR
mkdir -p "$DIR/same"

# run_script <library|design|thumbnail|tiles|lidded> <layout> <file>: the
# app on the file in the layout, driven by gridfinity-review-<script>.mitcad-ui to its
# end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/gridfinity-review-$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$2" --open "$3"
  for _ in $(seq 1 6000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.05
  done
  cp -f "$UI_LOG" "$DIR/$1-$REVIEW_VARIANT.log"
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1, $REVIEW_VARIANT: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "$1, $REVIEW_VARIANT: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1, $REVIEW_VARIANT: captured"
}

# command_width [<px>]: the Docked layout's Command panel opens <px> wide at
# the next start (its remembered width), or as wide as it opens by default
# without one. The docks' kept arrangement goes, which would give it the
# width it had at the last quit instead (mitcad#2070).
command_width() {
  mkdir -p "$(dirname "$CONF")"
  touch "$CONF"
  sed -i -e '/^\[dockState\]/,/^\[/{/^\[dockState\]/d;/^\[/!d}' -e '/^\[commandPanel\]/,/^\[/{/^dockWidth=/d}' "$CONF"
  [ -n "${1:-}" ] || return 0
  if grep -q '^\[commandPanel\]' "$CONF"; then
    sed -i "/^\[commandPanel\]/a dockWidth=$1" "$CONF"
  else
    printf '\n[commandPanel]\ndockWidth=%s\n' "$1" >> "$CONF"
  fi
}

# forget_parameters_window: Edit Parameters opens at its default place, size
# and column widths at the next start. The window keeps them in the settings
# (mitcad#6043), and the look's runs share one settings file: without this a
# variant's edit-parameters-default picture had the size the variant before
# it resized the window to (745 x 600 in place of 1200 px wide).
forget_parameters_window() {
  [ -f "$CONF" ] || return 0
  sed -i -e '/^\[parameters\]/,/^\[/{/^geometry=/d;/^columnWidths=/d}' "$CONF"
}

# variant_settings: the settings folder of the variant's own
# (REVIEW_VARIANT), which its starts share: nothing an earlier variant's
# windows kept, such as the size Edit Parameters was resized to, reaches it
# (mitcad#6162).
variant_settings() {
  export XDG_CONFIG_HOME=$UI_CONFIG/settings-$REVIEW_VARIANT
  CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
  mkdir -p "$XDG_CONFIG_HOME"
}

# dialog_titles <log>: each dialog picture the log tells of, by its file's
# name, with its window's title, added to <dir>/dialog-titles.txt.
dialog_titles() {
  sed -n "s|.*TestDriver: screenshot-dialog of [^ ]* '\(.*\)', [0-9]* x [0-9]* at .*, saved as .*/\([^/]*\)\$|\2: \1|p" \
    "$1" >> "$DIR/dialog-titles.txt"
}

# set_aside_same <window>...: each picture of the variant after the first,
# when the same as the one before it (a scroll that changed nothing), moved
# to <dir>/same/ and named in <dir>/same-pictures.txt.
set_aside_same() {
  local before="" window
  local -a same=()
  for window in "$@"; do
    if [ -n "$before" ] && cmp -s "$DIR/$before-$REVIEW_VARIANT.png" "$DIR/$window-$REVIEW_VARIANT.png"; then
      same+=("$window:$before")
    fi
    before=$window
  done
  for window in "${same[@]}"; do
    mv -f "$DIR/${window%%:*}-$REVIEW_VARIANT.png" "$DIR/same/"
    echo "${window%%:*}-$REVIEW_VARIANT.png: the same as ${window#*:}-$REVIEW_VARIANT.png" >> "$DIR/same-pictures.txt"
    echo "     ${window%%:*}-$REVIEW_VARIANT.png is the same as ${window#*:}-$REVIEW_VARIANT.png: set aside"
  done
}

# review_variant <layout-width-theme>: whether the look takes the variant's
# pictures (and, for floating-wide-light and -dark, the loading tiles):
# those REVIEW_VARIANTS lists (space-separated), every one without it.
review_variant() { [ -z "${REVIEW_VARIANTS:-}" ] || [[ " $REVIEW_VARIANTS " == *" $1 "* ]]; }

ui_start_display

# The library: the five Gridfinity designs, built once. Their configuration
# rows are not computed here: the ctest cli.gridfinity_library checks each.
built=""
if [ ! -f "$lib/gridfinity/gridfinity-baseplate.mitcad" ]; then
  built=1
  "$cli" library init "$lib" --id review-gridfinity --name "Gridfinity review" --license MIT --author "$author" \
    --homepage "$homepage" > /dev/null || ui_fail 'library init'
  python3 "$here/libraries/script_designs.py" --cli "$cli" --out "$lib" --designs "$here/libraries/gridfinity" \
    --work "$WORK/designs-work" --no-render --no-rows > "$DIR/designs.log" 2>&1 ||
    { cat "$DIR/designs.log"; ui_fail 'script_designs.py failed'; }
fi
# A library an earlier run made without an author or a web address gets
# them (mitcad#5612).
python3 -I - "$lib/mitcad-library.json" "$author" "$homepage" << 'EOF' || ui_fail "the library's author"
import json
import sys

path, author, homepage = sys.argv[1:]
with open(path, encoding="utf-8") as f:
    manifest = json.load(f)
if not manifest.get("authors") or not manifest.get("homepage"):
    manifest["authors"] = manifest.get("authors") or [author]
    manifest["homepage"] = manifest.get("homepage") or homepage
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, indent=2, ensure_ascii=False)
        f.write("\n")
EOF
# Their thumbnails, made once: Publish to Library's preview of each design
# (mitcad#5612; an earlier run's were the raw view), but the carry case's,
# which keeps the placeholder of a design without one. A library built by
# this run has none yet, though <dir> has an earlier run's previews.
if [ -n "$built" ] || [ ! -f "$DIR/thumbnail-gridfinity-bin-preview.png" ]; then
  # All in one start of MitCad (mitcad#7640); the input script names the same
  # designs in the same order.
  thumbnails=(gridfinity-bin gridfinity-baseplate gridfinity-drawer gridfinity-lidded-bin)
  for id in "${thumbnails[@]}"; do
    cp -f "$lib/gridfinity/$id.mitcad" "$WORK/thumbnail-$id.mitcad"
  done
  export MITCAD_TEST_COLOR_SCHEME=light REVIEW_VARIANT=designs REVIEW_THUMBNAIL_DESIGNS=$WORK
  echo "--- the thumbnails of ${thumbnails[*]}"
  command_width
  run_script thumbnail docked "$WORK/thumbnail-${thumbnails[0]}.mitcad"
  grep -E '^Library preview 512 x 512: the bodies at ' "$DIR/thumbnail-designs.log" | sed 's/^/     /'
  for id in "${thumbnails[@]}"; do
    grep -qE "TestDriver: library preview 512 x 512 saved as .*/thumbnail-$id-preview[.]png\$" \
      "$DIR/thumbnail-designs.log" || ui_fail "no preview of $id in this run (thumbnail-designs.log)"
    python3 "$here/libraries/view_preview.py" "$DIR/thumbnail-$id-preview.png" "$lib" "$id" ||
      ui_fail "view_preview.py: the thumbnail of $id"
  done
fi
# Recorded as a version: v1.0.0, or the next v1.<n>.0 on a library an
# earlier run tagged (without these thumbnails or without an author).
[ -d "$lib/.git" ] || g "$lib" init -q
if [ -n "$(git -C "$lib" status --porcelain)" ]; then
  g "$lib" add -A
  g "$lib" commit -q -m 'Gridfinity designs'
  g "$lib" tag "v1.$(git -C "$lib" tag -l 'v1.*' | wc -l | tr -d ' ').0"
fi
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > "$DIR/fetch.log" 2>&1 ||
  { cat "$DIR/fetch.log"; ui_fail 'library fetch'; }
# The design the bin goes into: empty but for a parameter.
"$cli" run "$here/ui-scripts/library-form.json" --save "$DIR/empty.mitcad" > "$DIR/empty.log" 2>&1 ||
  { cat "$DIR/empty.log"; ui_fail 'mitcad-cli: the empty design'; }

: > "$DIR/dialog-titles.txt"
: > "$DIR/same-pictures.txt"
for layout in floating docked; do
  for width in narrow wide; do
    if [ "$width" = narrow ]; then
      export REVIEW_MAIN_W=900 REVIEW_MAIN_H=700 REVIEW_DIALOG_W=560 REVIEW_DIALOG_H=600
      panel=""
    else
      export REVIEW_MAIN_W=1800 REVIEW_MAIN_H=1100 REVIEW_DIALOG_W=1600 REVIEW_DIALOG_H=1000
      panel=480
    fi
    # The Floating layout has no Command dock.
    [ "$layout" = docked ] || panel=""
    for theme in light dark; do
      review_variant "$layout-$width-$theme" || continue
      export MITCAD_TEST_COLOR_SCHEME=$theme REVIEW_VARIANT=$layout-$width-$theme
      if [ "$width" = narrow ]; then
        export REVIEW_FORM_PROPERTIES=$DIR/form-properties-$REVIEW_VARIANT.png
        export REVIEW_PARAMETERS_DEFAULT=$DIR/edit-parameters-default-$REVIEW_VARIANT.png
      else
        export REVIEW_FORM_PROPERTIES=$DIR/same/form-properties-$REVIEW_VARIANT.png
        export REVIEW_PARAMETERS_DEFAULT=$DIR/same/edit-parameters-default-$REVIEW_VARIANT.png
      fi
      echo "--- $REVIEW_VARIANT"
      variant_settings
      command_width "$panel"
      run_script library "$layout" "$DIR/empty.mitcad"
      if [ "$layout" = docked ]; then
        opened=$(grep -oE '^Command panel width [0-9]+' "$DIR/library-$REVIEW_VARIANT.log" | tail -1 | cut -d' ' -f4)
        expected=${panel:-300}
        [ -n "$opened" ] && [ "$opened" -ge $((expected - 10)) ] && [ "$opened" -le $((expected + 10)) ] ||
          ui_fail "$REVIEW_VARIANT: the Command panel is ${opened:-?} px wide, not $expected"
        echo "ok   the Command panel is $opened px wide"
      fi
      cp -f "$lib/gridfinity/gridfinity-baseplate.mitcad" "$DIR/baseplate.mitcad"
      command_width "$panel"
      forget_parameters_window
      run_script design "$layout" "$DIR/baseplate.mitcad"
      windows=(insert-from-library insert-from-library-lower placing-card
        placing-card-base placing-card-walls placing-card-interior edit-options-card edit-options-card-base
        edit-options-card-walls edit-options-card-interior configuration-panel edit-parameters
        edit-parameters-selected edit-parameters-form)
      dialogs=(insert-from-library insert-from-library-lower edit-parameters
        edit-parameters-selected edit-parameters-form)
      if [ "$width" = narrow ]; then
        windows+=(form-properties edit-parameters-default)
        dialogs+=(form-properties edit-parameters-default)
      fi
      for window in "${windows[@]}"; do
        [ -s "$DIR/$window-$REVIEW_VARIANT.png" ] || ui_fail "no picture $window-$REVIEW_VARIANT.png"
      done
      [ -s "$REVIEW_FORM_PROPERTIES" ] || ui_fail "no picture of Form Properties ($REVIEW_FORM_PROPERTIES)"
      [ -s "$REVIEW_PARAMETERS_DEFAULT" ] ||
        ui_fail "no picture of Edit Parameters at its default size ($REVIEW_PARAMETERS_DEFAULT)"
      # Taken at the dialog's default width, 1200 px (mitcad#5896), as the
      # test driver logs the picture's size.
      grep -qE "TestDriver: screenshot-dialog of [^ ]* '.*', 1200 x [0-9]+ at .*, saved as .*/edit-parameters-default-$REVIEW_VARIANT[.]png\$" \
        "$DIR/design-$REVIEW_VARIANT.log" ||
        ui_fail "$REVIEW_VARIANT: edit-parameters-default-$REVIEW_VARIANT.png is not 1200 px wide (design-$REVIEW_VARIANT.log)"
      dialog_titles "$DIR/library-$REVIEW_VARIANT.log"
      dialog_titles "$DIR/design-$REVIEW_VARIANT.log"
      for window in "${dialogs[@]}"; do
        grep -q "^$window-$REVIEW_VARIANT[.]png: " "$DIR/dialog-titles.txt" ||
          ui_fail "no title of the window in $window-$REVIEW_VARIANT.png"
      done
      # The click on Depth changed the picture: a row is selected
      # (mitcad#5852).
      ! cmp -s "$DIR/edit-parameters-$REVIEW_VARIANT.png" "$DIR/edit-parameters-selected-$REVIEW_VARIANT.png" ||
        ui_fail "$REVIEW_VARIANT: Edit Parameters shows no selected row"
      # The Form tab's picture has no scroll bar: the Baseplate's form fits
      # its view at both sizes (mitcad#6527).
      bar=$(grep '^Parameters Form tab scroll bar ' "$DIR/design-$REVIEW_VARIANT.log" | tail -1)
      if [[ $bar =~ ' hidden: needs '([0-9]+)' px of '([0-9]+)' px'$ ]] &&
        [ "${BASH_REMATCH[1]}" -le "${BASH_REMATCH[2]}" ]; then
        echo "ok   edit-parameters-form-$REVIEW_VARIANT.png: ${bar#Parameters }"
      else
        ui_fail "$REVIEW_VARIANT: the Form tab's scroll bar is not hidden (${bar:-not told in design-$REVIEW_VARIANT.log})"
      fi
      # No form's label elided and no value cut (mitcad#5610), in the
      # library's dialog and cards and in the design's panels.
      if grep -E ' layout: [^ ]+ label (elided, value [a-z]+|[a-z]+, value cut)$' \
        "$DIR/library-$REVIEW_VARIANT.log" "$DIR/design-$REVIEW_VARIANT.log"; then
        ui_fail "$REVIEW_VARIANT: a form's label elided or value cut (the lines above)"
      fi
      # The wide Docked cards stack no row of the bin's form (mitcad#6341):
      # each card's layout lines, from its command's start to the next's.
      # One row may (mitcad#6592): Preset on Edit Options, its value whole.
      # Its longest choice, "1x2x3 Half Grid Magnets", needs 177 px. Of the
      # form's 418 px the reset, fx and help buttons take 92, the label
      # column's gap 8 and the column at least 162 (the word "Compartments",
      # 92, its 48 of indentation and 22 after it): 156 are left, so its
      # label stands above it (docs/ui-reference/forms.md, A narrow form).
      # Place Component has no fx buttons, 36 px more, and stacks no row.
      if [ "$layout-$width" = docked-wide ]; then
        for card in "Place Component" "Edit Options"; do
          rows=$(awk -v start="Command $card started" \
            '/^Command .* started$/ { on = ($0 == start) } on && / layout: [^ ]+ label /' \
            "$DIR/library-$REVIEW_VARIANT.log")
          grep -q ' layout: Dividers_X label ' <<< "$rows" ||
            ui_fail "$REVIEW_VARIANT: no layout of the bin's form on the $card card (library-$REVIEW_VARIANT.log)"
          stacked=$(grep ' label stacked' <<< "$rows")
          but=""
          if [ "$card" = "Edit Options" ] && grep -q ' layout: Preset label stacked, value whole$' <<< "$stacked"; then
            stacked=$(grep -v ' layout: Preset label stacked, value whole$' <<< "$stacked")
            but=" but Preset (its longest choice needs 177 px, 156 are left)"
          fi
          if [ -n "$stacked" ]; then
            echo "$stacked"
            ui_fail "$REVIEW_VARIANT: rows stacked on the wide $card card (the lines above)"
          fi
          echo "ok   the $card card stacks no row$but"
        done
      fi
      set_aside_same insert-from-library insert-from-library-lower
      set_aside_same placing-card placing-card-base placing-card-walls placing-card-interior
      set_aside_same edit-options-card edit-options-card-base edit-options-card-walls edit-options-card-interior
      kept=0
      for window in "${windows[@]}"; do
        [ -f "$DIR/$window-$REVIEW_VARIANT.png" ] && kept=$((kept + 1))
      done
      echo "ok   $kept pictures of $REVIEW_VARIANT"
    done
  done
done

# A tile whose picture is still being read (mitcad#5850): the drawer
# baseplate's picture held (MITCAD_TEST_HOLD_PICTURES), its tile the loading
# square beside the carry case's without a picture, in the Floating layout's
# wide window, light and dark.
export REVIEW_MAIN_W=1800 REVIEW_MAIN_H=1100 REVIEW_DIALOG_W=1600 REVIEW_DIALOG_H=1000
export MITCAD_TEST_HOLD_PICTURES=gridfinity-drawer
for theme in light dark; do
  review_variant "floating-wide-$theme" || continue
  export MITCAD_TEST_COLOR_SCHEME=$theme REVIEW_VARIANT=floating-wide-$theme
  echo "--- the tiles, $REVIEW_VARIANT"
  variant_settings
  command_width
  run_script tiles floating "$DIR/empty.mitcad"
  [ -s "$DIR/insert-from-library-tiles-$REVIEW_VARIANT.png" ] ||
    ui_fail "no picture insert-from-library-tiles-$REVIEW_VARIANT.png"
  dialog_titles "$DIR/tiles-$REVIEW_VARIANT.log"
  grep -q "^insert-from-library-tiles-$REVIEW_VARIANT[.]png: " "$DIR/dialog-titles.txt" ||
    ui_fail "no title of the window in insert-from-library-tiles-$REVIEW_VARIANT.png"
  echo "ok   the loading tile of $REVIEW_VARIANT"
done
unset MITCAD_TEST_HOLD_PICTURES

# The lidded bin (mitcad#7933), placed by mitcad-cli in a folder of its own
# with the designs it takes from the library, seen once.
if review_variant floating-wide-light; then
  export MITCAD_TEST_COLOR_SCHEME=light REVIEW_VARIANT=floating-wide-light
  echo "--- the lidded bin, $REVIEW_VARIANT"
  scene=$WORK/lidded
  mkdir -p "$scene"
  cp -f "$lib/gridfinity/gridfinity-bin.mitcad" "$scene/bin.mitcad"
  if ! "$cli" run "$here/ui-scripts/gridfinity-review-lidded-colors.json" \
    --open "$lib/gridfinity/gridfinity-lidded-bin.mitcad" --save "$scene/lidded.mitcad" > "$DIR/lidded-scene.log" 2>&1; then
    cat "$DIR/lidded-scene.log"
    ui_fail "mitcad-cli: the lidded bin in two colors"
    exit 1
  fi
  if ! (cd "$scene" && "$cli" run "$here/ui-scripts/gridfinity-review-lidded.json" --save "$scene/scene.mitcad") \
    >> "$DIR/lidded-scene.log" 2>&1; then
    cat "$DIR/lidded-scene.log"
    ui_fail "mitcad-cli: the lidded bins' design"
    exit 1
  fi
  variant_settings
  command_width
  run_script lidded floating "$scene/scene.mitcad"
  for what in closed open printing stackable neighbors latch hinge latch-section hinge-section hinge-open-section; do
    [ -s "$DIR/lidded-$what-$REVIEW_VARIANT.png" ] || ui_fail "no picture lidded-$what-$REVIEW_VARIANT.png"
  done
  echo "ok   the lidded bin's pictures"
fi
command_width
ui_finish "Gridfinity review pictures in $DIR (the dialogs' titles in $DIR/dialog-titles.txt, pictures that repeat another in $DIR/same-pictures.txt)"
