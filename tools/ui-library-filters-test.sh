#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/library/PartFilters.cpp app/library/EmptyList.cpp app/library/PartPicker.cpp
# check-all sources: app/library/PartGridLook.cpp app/library/RowDetails.cpp app/files/LibraryDialogs.cpp
# check-all sources: core/vcs/src/library tools/ui-scripts/library-filters.mitcad-ui
# check-all sources: tools/ui-scripts/library-filters-library.sh
# The Filters panel of Insert from Library (mitcad#7929) through the real UI,
# the input script tools/ui-scripts/library-filters.mitcad-ui, with two small
# libraries made here (mitcad-cli) and fetched from local git repositories:
# each filter set in the panel and what it hides, Esc that closes the panel
# and not the window, a filter taken off by its chip, a search in a group
# that has nothing for it, and a size searched for, which Place Component
# starts with.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-filters-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# In the run's own data folder, which ui_cleanup takes away.
work=$UI_DATA/library-filters
mkdir -p "$work"
export MITCAD_LIBRARIES_DIR=$work/cache
bash "$here/ui-scripts/library-filters-library.sh" "$cli" "$work" ||
  { ui_fail 'the libraries of the filters'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-filters.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/empty.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the library filters driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the library filters driver failed'; exit 1; }
ui_expect_log 'Library browser start size M5x20 from the search' 'the size searched for'
ui_expect_log 'TestDriver: done' 'every step of the filters passed'
ui_finish 'UI Filters of Insert from Library'
