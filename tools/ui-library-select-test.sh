#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/library/PartPicker.cpp
# check-all sources: app/library/SelectedDetails.cpp app/library/TilePictures.cpp app/framework/BackgroundCheck.hpp
# check-all sources: app/commands/MountCommands.cpp app/library/PlacingOptions.cpp core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/library-select.mitcad-ui tools/ui-scripts/library-select.py
# The component selected in Insert from Library, read by itself after the
# tiles (mitcad#7269), through the real UI: the input script
# tools/ui-scripts/library-select.mitcad-ui on a library of 48 components in
# four groups (tools/ui-scripts/library-select.py makes it and checks the
# log): a group opened, two groups one right after the other, a component
# inserted right after it is selected, the window closed at once.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-select-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# In the run's own data folder, which ui_cleanup takes away.
work=$UI_DATA/library-select
mkdir -p "$work"
export MITCAD_LIBRARIES_DIR=$work/cache
python3 -I "$here/ui-scripts/library-select.py" make "$cli" "$work" "$MITCAD_LIBRARIES_DIR" ||
  { ui_fail 'the library of 48 components was not made'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-select.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/empty.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the library selection driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the library selection driver failed'; exit 1; }
ui_expect_log 'TestDriver: done' 'every step of the selection passed'
python3 -I "$here/ui-scripts/library-select.py" check "$UI_LOG" ||
  { grep -E '^(Library|Part picker) ' "$UI_LOG" >&2; ui_fail 'what was read, and when, is not right'; exit 1; }
ui_finish 'UI Insert from Library: the component selected'
