#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/LibraryWindowSize.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/library/PlacingOptions.cpp app/library/RowDetails.cpp app/library/OptionChooser.cpp
# check-all sources: app/commands/MountCommands.cpp app/MainWindowComponentOptions.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/ReplaceComponentDialog.cpp app/framework/FitToScreen.cpp tools/cli
# check-all sources: core/vcs/src/library core/model-api/src/mounts.rs tools/ui-scripts/library-card.mitcad-ui
# check-all sources: tools/ui-scripts/library-card-library.sh
# Insert from Library without options (mitcad#6923) through the real UI, the
# input script tools/ui-scripts/library-card.mitcad-ui, with a library of
# three synthetic components without mount frames made here (mitcad-cli) and
# fetched from a local git repository: the size chosen on Place Component's
# card, placed at the origin in one undo step, the card closed; a component
# without options, a copy, a size found by its article number, the window's
# size kept, and Replace Component choosing the size in the window, whose
# Standards filter names it (mitcad#7833).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-card-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# In the run's own data folder, which ui_cleanup takes away.
work=$UI_DATA/library-card
mkdir -p "$work"
export MITCAD_LIBRARIES_DIR=$work/cache
bash "$here/ui-scripts/library-card-library.sh" "$cli" "$work" || { ui_fail 'the library of the card'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-card.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/empty.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the library card driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the library card driver failed'; exit 1; }
ui_expect_log 'Placing options size Long' 'another size chosen on the card'
ui_expect_log 'test-card/spacer has no mount frame: dropped in at the origin' 'placed at the origin'
ui_expect_log 'Library browser start size Long from the search' "the size of an article's number"
ui_expect_log 'Library browser window opened at 1240x760 (kept size)' "the window's size kept"
ui_expect_log 'Replace Component: library part test-card/spacer chosen' 'Replace Component chose in the window'
ui_expect_log 'Library browser row Short: designation JIS B 1354 S' "the size named by the region chosen there"
ui_expect_log 'TestDriver: done' 'every step of the card without a mount frame passed'
ui_finish 'UI Insert from Library and its card'
