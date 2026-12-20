#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMovement.cpp app/motion/MovementLevels.cpp app/MainWindowJoints.cpp
# check-all sources: app/files/MainWindowLocks.cpp core/model/src/document/movement.rs tools/cli
# The Mode's movement levels (mitcad#5279) on macOS, through the test
# driver (tools/ui-scripts/movement-levels.mitcad-ui, the same script as
# the Linux and Windows tests') on the three cylinders movement-levels.json
# makes: at Joints a drag on the component no joint holds selects with a
# window and the jointed one moves along its slider; at Play the loose one
# is posed and the jointed one shown moved, the design unmodified; opened
# read-only, a drag poses the loose one.
# Usage: tools/ui-macos-movement-levels-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-movement-levels}"
ui_fixture_documents
# QFileDialog restores QtProject's last directory before applying the
# fixture folder. The test only needs its own files, so keep the launch
# from enumerating the real Documents folder even during that restore.
export MITCAD_MOVEMENT_TEST_APP=$UI_APP
UI_APP=$UI_ROOT/movement-app
cat > "$UI_APP" <<'SH'
#!/bin/bash
documents=$(python3 -c 'from pathlib import Path; print((Path.home() / "Documents").resolve())') || exit 2
exec /usr/bin/sandbox-exec -D "USER_DOCUMENTS=$documents" \
  -p '(version 1) (allow default) (deny file-read* (subpath (param "USER_DOCUMENTS")))' \
  "$MITCAD_MOVEMENT_TEST_APP" "$@"
SH
chmod 700 "$UI_APP" || exit 2
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
"$2" run "$here/ui-scripts/movement-levels.json" --save "$files/movement-levels.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/movement-levels.mitcad-ui \
  ui_run_app movement-levels --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$files/movement-levels.mitcad"
ui_expect_log '^Mode: Joints \(chosen\)$' 'the Mode chosen at Joints'
ui_expect_log '^Dragged Stem:1 to \(' 'at Joints the jointed component moved along its slider'
ui_expect_log '^Play: Stem:1 shown moved along its joints, nothing kept$' 'at Play the jointed component shown moved'
ui_expect_log '^Mode: Play \(the design is read-only\)$' 'the read-only window at Play'
ui_expect_log 'TestDriver: done' 'the movement levels'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt movement-levels'
