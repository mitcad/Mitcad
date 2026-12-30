#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-area-operations-looks-test.sh app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp tools/cli
# check-all sources: tools/ui-scripts/area-operations.json tools/ui-scripts/area-operations-looks.mitcad-ui
# Pictures of Extrude with New Bodies (mitcad#7513), for a look review
# against docs/ui-conventions.md: the preview of areas that touch, each a
# body by itself, and Operation's open drop-down, in the Floating and the
# Docked layout (an app start each), light and dark (switched in the script
# with Qt's GTK platform theme):
#   <layout>-<scheme>-{preview,operations}.png
# in ui-area-operations-looks of MITCAD_UI_LOG_DIR when that is given, else
# in the test's work folder, which is left. The input script,
# tools/ui-scripts/area-operations-looks.mitcad-ui, checks what is shown;
# here each picture is there and the two schemes' differ.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-area-operations-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-area-operations-looks.XXXXXX") || exit 2
trap ui_cleanup EXIT
"$cli" run "$here/ui-scripts/area-operations.json" --save "$work/area-operations.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

pictures=$work
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-area-operations-looks
  mkdir -p "$pictures"
fi
started=$work/started.stamp
touch "$started"
export MITCAD_TEST_WORK=$pictures
export MITCAD_TEST_INPUT=$here/ui-scripts/area-operations-looks.mitcad-ui
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
ui_start_display
for layout in floating docked; do
  export XDG_CONFIG_HOME=$UI_CONFIG/$layout MITCAD_TEST_LAYOUT=$layout
  mkdir -p "$XDG_CONFIG_HOME"
  ui_start_app --ui=qt "--chrome=$layout" --no-mcp --no-native-dialogs --open "$work/area-operations.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($layout)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "New Bodies previewed and Operation open in the $layout layout"
done
for layout in floating docked; do
  for picture in preview operations; do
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
ui_finish "UI pictures of Extrude's New Bodies"
