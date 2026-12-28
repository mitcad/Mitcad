#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/SettingsFullScreen.cpp app/framework/SettingsFullScreen.hpp
# check-all sources: app/framework/SettingsWindow.cpp app/framework/SettingsWindow.hpp app/view/ViewController.cpp
# check-all sources: app/platform/macos/MacChrome.mm app/platform/MacChrome.hpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp
# check-all sources: tools/ui-scripts/settings-full-screen-macos.mitcad-ui
# The macOS Settings window over a design in the system's full screen
# (mitcad#7289, GitHub mitcad/Mitcad#2014) in the shared Qt UI, in the
# Floating and the Docked layout, with a second design window on the
# desktop: tools/ui-scripts/settings-full-screen-macos.mitcad-ui. Entered by
# the green button and by View › Full Screen, Settings opens from the
# system's menu, Cmd+comma, a settings button and the command search over
# the design, without the system switching to another Space; one open before
# comes over it when asked for; Cmd+W closes it alone; out of full screen it
# is an ordinary window again.
# Usage: tools/ui-macos-settings-full-screen-test.sh <app> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo "usage: $0 <app> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=180

for layout in floating docked; do
  echo "--- $layout: Settings over the full-screen design"
  # Settings of its own for each layout.
  export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-$layout
  mkdir -p "$MITCAD_SETTINGS_DIR"
  MITCAD_TEST_INPUT=$here/ui-scripts/settings-full-screen-macos.mitcad-ui \
    ui_run_app "settings-full-screen-$layout" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
    "--chrome=$layout" --demo
  ui_expect_log '^TestDriver: done' "$layout: Settings stayed with its design in and out of full screen"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed assertion"
  grep -E '^Full screen system |^Settings: (over|an ordinary)|^TestDriver: the active Space' "$UI_LOG_FILE" | sed 's/^/     /'
  [ "$UI_FAILURES" = 0 ] || exit 1
done

echo 'PASS: Qt: Settings over the full-screen design'
