#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildPipingCommand.cpp app/commands/BuildCommands.cpp app/cloud/PipingLibraries.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/NamedIconTile.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ValueStep.cpp app/framework/CommandLayout.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowFlexEdit.cpp app/files/Libraries.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/pipe_fit.rs core/model/src/piping_parts.rs core/model/src/document/pipe_ends.rs
# check-all sources: core/model-build core/model-api/src/piping.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/build-piping.mitcad-ui tools/ui-scripts/build-piping.json tools/ui-scripts/piping
# check-all sources: tools/ui-piping-lib.sh
# Piping (mitcad#7161) through the real UI, the shared input script
# tools/ui-scripts/build-piping.mitcad-ui (also run by
# tools/ui-windows-build-piping-test.ps1 and
# tools/ui-macos-build-piping-test.sh), with the test library of
# tools/ui-scripts/piping made here: the group shown once a subscribers'
# library is on the computer, the choices narrowing, a line by clicked ends,
# a pipe to an end, a flange set with a weld seam, an edit and Undo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-piping-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-piping-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-piping.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

piping_design "$cli" "$here/ui-scripts" "$work" > "$work/make.log" 2>&1 ||
  { cat "$work/make.log"; ui_fail 'the test library and the design were not made'; }

# The application's own library cache: empty.
export MITCAD_LIBRARIES_DIR=$work/cache
export MITCAD_TEST_FINE=ctrl
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-piping.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-piping.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the piping driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Piping: shown' 'the group comes with the library'
ui_expect_log '0 library design(s) read' "the panel opens without a library's design"
ui_expect_log 'length 568.000 to an end' 'a pipe as long as it is to the end picked'
ui_expect_log 'Piping flange set: gasket, flange, bolt' 'a flange with what goes with it'
ui_expect_log 'TestDriver: done' 'a line of pipes, a flange set, an edit and Undo'
ui_finish 'UI piping'
