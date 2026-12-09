#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/ShortcutBindings.hpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/DisabledShortcutNotice.cpp app/framework/ShortcutSequenceWait.cpp app/MainWindow.cpp
# check-all sources: app/framework/MessageBand.cpp app/MainWindowVisibility.cpp app/commands/SketchCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/shortcut-conflicts.mitcad-ui tools/ui-scripts/shortcut-conflicts.json
# Conflicting shortcuts found and put right (mitcad#3804, GitHub
# mitcad/Mitcad#1282) through the real UI, the input script
# tools/ui-scripts/shortcut-conflicts.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/shortcut-conflicts.json), with A saved for View ›
# Show › Origins while A is the sketch's default key of Hide/Show
# Constraints and Dimensions: Keyboard Shortcuts' Only conflicting shortcuts
# shows the two rows; A in the 3D view does nothing and the message band
# says why, with Open Keyboard Shortcuts, which opens that window on A's
# conflicts; in a sketch A still runs Hide/Show Constraints and
# Dimensions; its key cleared, the conflict goes, and after OK A shows or
# hides the origins.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shortcut-conflicts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-shortcut-conflicts.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-conflicts.mitcad-ui
"$cli" run "$here/ui-scripts/shortcut-conflicts.json" --save "$work/conflicts.mitcad" || exit 1
# A saved for Origins, as Keyboard Shortcuts saves a key of the user's.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[shortcuts]\nview.show_origins=A\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/conflicts.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'shortcut conflicts driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Keyboard Shortcuts only conflicting: on (Hide/Show Constraints and Dimensions, Origins)' \
  'Only conflicting shortcuts shows both commands'
ui_expect_log 'Message band: warning The shortcut A is disabled because it conflicts: A is used by both' \
  'A in the 3D view says why it does nothing'
ui_expect_log 'Keyboard Shortcuts showing conflicts of A in ' 'Open Keyboard Shortcuts shows the conflicts of A'
ui_expect_log 'Keyboard Shortcuts marked conflicts: none' 'a cleared key puts the conflict right'
ui_expect_log 'View show origins: ' 'A is the key of Origins again'
ui_expect_log 'TestDriver: done' 'every step of the shortcut conflicts passed'
ui_finish 'UI shortcut conflicts'
