#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/library/ComponentForm.cpp app/library/EditOptionsPanel.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/library/PlacingOptions.cpp app/commands/MountCommands.cpp
# check-all sources: app/commands/EditOptionsCommand.cpp app/MainWindowComponentOptions.cpp
# check-all sources: app/forms/ParameterForm.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/library-form.mitcad-ui tools/ui-scripts/library-form.json
# check-all sources: tools/ui-scripts/library-form-cable-box.json
# The form of a configurable library design in Place Component, where Insert
# from Library leads (mitcad#6923), and in Edit Options (mitcad#2691) on macOS, through the test driver
# (tools/ui-scripts/library-form.mitcad-ui, the same script as the Linux
# test's), with a library of one synthetic cable box made here and fetched
# from a local git repository: the form on the card, Length typed
# and placed, the same values inserted again reusing the component,
# Edit Options changing one occurrence only, and a box placed unchanged
# named after its length by each Edit Options (mitcad#7601).
# Usage: tools/ui-macos-library-form-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-library-form}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache MITCAD_TEST_WORK=$files
lib=$files/test-forms
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-forms --name "Test forms" --license MIT &&
    "$2" run "$here/ui-scripts/library-form-cable-box.json" --save "$files/cable-box.mitcad" &&
    "$2" library add "$lib" "$files/cable-box.mitcad" --id cable-box --name "Cable box" --designation "Cable box {Length}" \
      --category boxes &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test design' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" &&
    "$2" run "$here/ui-scripts/library-form.json" --save "$files/library-form.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/library-form.mitcad-ui \
  ui_run_app library-form --ui=qt --no-recovery --no-mcp --open "$files/library-form.mitcad"
ui_expect_log '^Placing options form of test-forms/cable-box$' 'Place Component shows the form'
ui_expect_log ': reused$' 'the same values again reuse the component'
ui_expect_log 'TestDriver: done' 'the form inserted, reused and changed one occurrence in one undo step each'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Insert from Library form'
