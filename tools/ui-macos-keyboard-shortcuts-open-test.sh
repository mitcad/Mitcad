#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/ShortcutClick.cpp app/MainWindowShortcuts.cpp
# check-all sources: app/framework/CommandRegistry.cpp app/framework/ShortcutSequenceWait.cpp app/framework/Ribbon.cpp
# check-all sources: app/framework/ShortcutSets.cpp app/MainWindowStart.cpp app/simulate/MainWindowSimulate.cpp
# check-all sources: app/framework/TestDriverChrome.cpp tools/cli tools/ui-scripts/keyboard-shortcuts-open.json
# check-all sources: tools/ui-scripts/keyboard-shortcuts-open.mitcad-ui tools/ui-scripts/keyboard-shortcuts-keys.mitcad-ui
# Keyboard Shortcuts open beside the work, the workspaces' keys and Fixed by
# its key from Design (mitcad#7828, GitHub mitcad/Mitcad#2076) in the Qt
# frontend on macOS, as tools/ui-keyboard-shortcuts-open-test.sh on Linux:
# its two shared scripts, the first Floating and the second Docked after a
# restart, then the other way round with a new user's settings.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-keyboard-shortcuts-open-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-keyboard-shortcuts-open-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=150
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK" "$MITCAD_SETTINGS_DIR/mitcad.org"
design=$MITCAD_TEST_WORK/shortcuts.mitcad
"$cli" run "$here/ui-scripts/keyboard-shortcuts-open.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run keyboard-shortcuts-open.json' >&2; exit 1; }
# The two designs in one frame's tabs, as app.ui-macos-document-frames.
export MITCAD_TEST_DOCUMENT_FRAMES=1

run_script() { # the script's name, the layout
  MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui \
    ui_run_app "$1-$2" --ui=qt "--chrome=$2" --no-recovery --no-mcp --no-native-dialogs --open "$design"
  ui_expect_log '^TestDriver: done' "$1, $2: every step"
  ui_expect_no_log '^TestDriver: FAIL' "$1, $2: no failed driver assertion"
}

for order in 'floating docked' 'docked floating'; do
  # A new user's settings: no set that the order before left.
  : > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
  run_script keyboard-shortcuts-open "${order% *}"
  run_script keyboard-shortcuts-keys "${order#* }"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS keyboard shortcuts open beside the work'
