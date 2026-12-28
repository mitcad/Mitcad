#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/MainWindowComponentOptions.cpp app/library/PlacingOptions.cpp
# check-all sources: app/library/MountFrames.cpp app/library/ComponentForm.cpp app/forms/ParameterForm.cpp
# check-all sources: app/forms/FormData.cpp app/library/RowDetails.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/document/mount_size.rs core/model/src/document/hole_way.rs
# check-all sources: tools/ui-scripts/mount-size-by-hole-looks.mitcad-ui tools/ui-scripts/mount-size-by-hole-looks.json
# check-all sources: tools/ui-scripts/mount-size-bolt.json tools/cli
# Pictures of Place Component's card with the size by the hole
# (mitcad#6920), for a look review against docs/ui-conventions.md: a
# synthetic bolt of a library made here (mitcad-cli) on a hole tapped M8, a
# plain one and one no size fits, in the light and the dark scheme (Qt's
# GTK platform theme, MITCAD_TEST_COLOR_SCHEME), one app start each:
#   by-thread-<scheme>.png, by-diameter-<scheme>.png, none-<scheme>.png
#   (the card alone) and window-<scheme>.png (the marker "End A" in the view)
# in ui-mount-size-by-hole-looks of MITCAD_UI_LOG_DIR when that is given,
# else in the test's work folder. The input script,
# tools/ui-scripts/mount-size-by-hole-looks.mitcad-ui, checks the Size and
# the row shown, its designation in that one place (mitcad#7050); here each picture is there and the two schemes' differ.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mount-size-by-hole-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-mount-size-by-hole-looks.XXXXXX") || exit 2
trap ui_cleanup EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-holes
g() { git -C "$lib" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }

"$cli" library init "$lib" --id test-holes --name "Test holes" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/mount-size-bolt.json" --save "$work/bolt.mitcad" \
  > "$work/bolt.log" 2>&1 || { cat "$work/bolt.log"; ui_fail 'mitcad-cli: the bolt'; }
"$cli" library add "$lib" "$work/bolt.mitcad" --id bolt --name Bolt --category bolts > /dev/null ||
  ui_fail 'library add bolt'
g add -A
g commit -q -m 'Test design'
g tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
design=$work/mount-size-by-hole-looks.mitcad
"$cli" run "$here/ui-scripts/mount-size-by-hole-looks.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

pictures=$work
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-mount-size-by-hole-looks
  mkdir -p "$pictures"
fi
started=$work/started.stamp
touch "$started"
export MITCAD_TEST_WORK=$pictures
export MITCAD_TEST_INPUT=$here/ui-scripts/mount-size-by-hole-looks.mitcad-ui
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
# A window high enough that the card does not scroll: the size's line, the
# fields and the designation are all in the pictures.
UI_SCREEN_HEIGHT=1200
ui_start_display
for scheme in light dark; do
  export MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_SCHEME=$scheme
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($scheme)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($scheme)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Colour scheme in effect: $scheme " "the $scheme scheme"
  ui_expect_log 'TestDriver: done' "the card by the thread, by the diameter and with no size that fits ($scheme)"
done
for picture in window by-thread by-diameter none; do
  for scheme in light dark; do
    file=$pictures/$picture-$scheme.png
    { [ -s "$file" ] && [ "$file" -nt "$started" ]; } || { ui_fail "no picture $picture-$scheme.png"; exit 1; }
    echo "ok   $file"
  done
  if cmp -s "$pictures/$picture-light.png" "$pictures/$picture-dark.png"; then
    ui_fail "$picture-dark.png is the light picture"
    exit 1
  fi
done
ui_finish "UI pictures of Place Component's size by the hole"
