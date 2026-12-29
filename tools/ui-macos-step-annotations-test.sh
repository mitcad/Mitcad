#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/StepAnnotations.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/view/AnnotationsWindow.cpp geometry/io core/model-api/src/step_annotations.rs tools/cli
# The annotations of STEP AP242 files (mitcad#7236) in the Qt frontend on
# macOS, as tools/ui-step-annotations-test.py on Linux and Windows: the
# Export dialog's option by the file's schema, an export and an import with
# its report, in both themes.
# Usage: tools/ui-macos-step-annotations-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-step-annotations-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
# The shared workflow chooses Hybrid in the New Design dialog.
export MITCAD_DESIGN_PRESET=ask
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK" "$MITCAD_SETTINGS_DIR/mitcad.org" || exit 1
# The shared workflow selects its STEP fixtures in this directory.
printf '[fileDialogs]\nimport=%s\n' "$MITCAD_TEST_WORK" > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini" || exit 1
python3 "$here/ui-step-annotations-test.py" prepare "$2" "$MITCAD_TEST_WORK" || exit 1
UI_TIMEOUT=210
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/step-annotations.mitcad-ui \
  ui_run_app step-annotations --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/design.mitcad"
ui_expect_log '^TestDriver: quit' 'annotations out and in with a STEP AP242 file'
ui_expect_no_log 'TestDriver: FAIL' 'all STEP annotation assertions passed'
[ "$UI_FAILURES" = 0 ] || exit 1
python3 "$here/ui-step-annotations-test.py" verify "$MITCAD_TEST_WORK" || exit 1
echo 'PASS: Qt annotations of STEP AP242 files'
