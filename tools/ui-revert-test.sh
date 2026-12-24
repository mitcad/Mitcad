#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowRevert.cpp app/files/FileCommands.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/files/Autosave.cpp app/MainWindow.cpp app/framework/CommandRegistry.cpp app/framework/TestDriverFiles.cpp
# check-all sources: tools/cli tools/ui-scripts/revert.mitcad-ui tools/ui-scripts/design-file-lock.json
# File › Revert (mitcad#6256, GitHub mitcad/Mitcad#1859) through the real UI,
# by the shared driver script tools/ui-scripts/revert.mitcad-ui (its head
# says what each step checks; also run by tools/ui-windows-revert-test.ps1
# and tools/ui-macos-revert-test.sh): Cancel keeps the changes, Revert shows
# the design as saved with no undo and no autosave left, and a file that
# cannot be read leaves the open design as it is.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-revert-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-revert.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
# Autosave every 2 s for the test, into a folder the script reads.
export MITCAD_TEST_AUTOSAVE_SECONDS=2 MITCAD_AUTOSAVE_DIR=$work/autosave
"$cli" run "$here/ui-scripts/design-file-lock.json" --save "$work/part.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
cp "$work/part.mitcad" "$work/as-saved.mitcad"
echo 'no design' > "$work/damaged.mitcad"

export MITCAD_TEST_INPUT=$here/ui-scripts/revert.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/part.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Revert: Cancel, the design as saved, a file that cannot be read"
ui_finish "UI File › Revert test"
