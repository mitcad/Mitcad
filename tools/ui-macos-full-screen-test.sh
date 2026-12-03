#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFullScreen.cpp app/platform/macos/MacChrome.mm app/platform/MacChrome.hpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp app/framework/TestDriverWindowFit.cpp
# check-all sources: tools/ui-scripts/full-screen-macos.mitcad-ui
# View › Full Screen on macOS (mitcad#3150, a follow-up of mitcad#3100) in
# the shared Qt UI, in the Floating and the Docked layout:
# tools/ui-scripts/full-screen-macos.mitcad-ui, the steps of the Linux and
# Windows tests' tools/ui-scripts/full-screen.mitcad-ui without F11 (macOS
# has no default key). View › Full Screen and the system's own full screen
# (Control+Command+F, the green button) enter and leave it from a normal
# window, back at its place and size, and from a zoomed one, zoomed again;
# the entry's check mark follows the system's state, its animation waited
# for.
# Usage: tools/ui-macos-full-screen-test.sh <app> <output directory>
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
export MITCAD_TEST_STEP_MS=100

for layout in floating docked; do
  echo "--- $layout: View › Full Screen and the system's full screen"
  find "$MITCAD_SETTINGS_DIR" -name '*.ini' -exec rm -f {} +
  MITCAD_TEST_INPUT=$here/ui-scripts/full-screen-macos.mitcad-ui \
    ui_run_app "full-screen-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout"
  ui_expect_log '^TestDriver: done' "$layout: full screen steps completed"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed full screen assertion"
  grep -E '^Full screen |^TestDriver: window place' "$UI_LOG_FILE" | sed 's/^/     /'
  [ "$UI_FAILURES" = 0 ] || exit 1
done

echo 'PASS: Qt: View › Full Screen and the system full screen'
