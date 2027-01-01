#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildDeleteCommand.cpp app/framework/CommandSessionWholeThings.cpp
# check-all sources: tools/ui-build-connections-fixture.sh tools/ui-scripts/build-delete-looks.mitcad-ui
# check-all sources: tools/ui-scripts/build-delete.json tools/cli
# check-all sources: app/MainWindowJointHighlight.cpp app/framework/JointHighlight.cpp
# Pictures of the Build tab's Delete (mitcad#7845), for a look review against
# docs/ui-conventions.md: each choice of what a click takes with its picks,
# the red preview, the lists and what goes along and stays, in the Floating
# and the Docked layout (an app start each), light and dark (switched in the
# script with Qt's GTK platform theme):
#   <layout>-<scheme>-{components,bodies,operations}.png
# in ui-build-delete-looks of MITCAD_UI_LOG_DIR when that is given, else in
# the test's folder under build/. The input script,
# tools/ui-scripts/build-delete-looks.mitcad-ui, checks what is picked; here
# each picture is there and the two schemes' differ.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-delete-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-connections-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-delete-looks.XXXXXX") || exit 2
trap ui_cleanup EXIT
make_build_connections_fixture "$cli" "$here/ui-scripts" "$work" build-delete > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log"; ui_fail 'mitcad-cli: the library and the design'; exit 1; }

pictures=$work
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-build-delete-looks
  mkdir -p "$pictures"
fi
started=$work/started.stamp
touch "$started"
export MITCAD_TEST_WORK=$pictures
export MITCAD_TEST_INPUT=$here/ui-scripts/build-delete-looks.mitcad-ui
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  export XDG_CONFIG_HOME=$UI_CONFIG/$layout MITCAD_TEST_LAYOUT=$layout
  mkdir -p "$XDG_CONFIG_HOME"
  ui_start_app --ui=qt "--chrome=$layout" --no-mcp --no-native-dialogs --open "$work/build-delete.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($layout)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Delete's three choices with picks in the $layout layout"
done
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  for picture in components bodies operations; do
    for scheme in light dark; do
      file=$pictures/$layout-$scheme-$picture.png
      { [ -s "$file" ] && [ "$file" -nt "$started" ]; } || { ui_fail "no picture $layout-$scheme-$picture.png"; exit 1; }
      echo "ok   $file"
    done
    if cmp -s "$pictures/$layout-light-$picture.png" "$pictures/$layout-dark-$picture.png"; then
      ui_fail "$layout-dark-$picture.png is the light picture"
      exit 1
    fi
  done
done
ui_finish "UI pictures of the Build tab's Delete"
