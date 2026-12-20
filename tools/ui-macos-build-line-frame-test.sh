#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Profile Frame's default row and one-step swap in the shared Qt test.
# Usage: tools/ui-macos-build-line-frame-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
. "$here/ui-build-line-frame-fixture.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-line-frame}"
UI_TIMEOUT=300
work=$(mktemp -d "$UI_ROOT/build-line-frame.XXXXXX") || exit 1
make_build_line_frame_fixture "$2" "$here/ui-scripts" "$work" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/build-line-frame.mitcad-ui \
  ui_run_app build-line-frame --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$work/build-line-frame.mitcad"
ui_expect_log 'TestDriver: done' 'the default row stayed and the frame swapped in one undo step'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt profile frame'
