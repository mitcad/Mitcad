#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserControllerCam.cpp app/browser/BrowserPanel.cpp app/browser/CamRows.cpp
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependencyRows.cpp app/MainWindowComments.cpp
# check-all sources: app/files/VersionHistory.cpp app/files/VersionComparison.cpp app/files/MainWindowVersions.cpp
# check-all sources: core/model-diff/src/cam core/model-diff/src/cam.rs core/model/src/cam core/model/src/document/comments.rs
# check-all sources: core/model/src/document/comments_cam.rs core/model-commands/src/document/dependencies.rs core/model-commands/src/document/dependencies tools/cli
# check-all sources: tools/ui-scripts/cam-design-services.mitcad-ui tools/ui-scripts/cam-design-services.json
# The CAM in the design's services (mitcad#7223) on macOS, through the test
# driver (tools/ui-scripts/cam-design-services.mitcad-ui, the same script as
# the Linux and Windows tests'): a pocket's feed changed and its two
# versions compared, where a click on the pocket selects its row;
# Dependencies… from the sketch to the pocket and back; a comment on the
# pocket, its mark on the pocket's row, and a click on it in the Comments
# panel.
# Usage: tools/ui-macos-cam-design-services-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-design-services}"
UI_TIMEOUT=100
# The design's folder becomes a project: outside the source repository, as
# in tools/ui-macos-workflow-test.sh.
work=$(cd "$UI_ROOT" && pwd)/shop
mkdir -p "$work"
"$2" run "$here/ui-scripts/cam-design-services.json" --save "$work/plate.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$work MITCAD_TEST_INPUT=$here/ui-scripts/cam-design-services.mitcad-ui \
  ui_run_app cam-design-services --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$work/plate.mitcad"
ui_expect_log 'Version History selects Pocket 1: in the Browser' 'a changed feed compared, a click on its operation'
ui_expect_log 'Browser comment marks: Root/CAM/Setup 1/Pocket 1' "the commented operation's row marked"
ui_expect_log 'Comment target shown: C1: Pocket 1 [(]in the Browser[)]' 'a click on the comment selects the operation'
ui_expect_log 'TestDriver: done' 'versions compared, Dependencies… from the sketch to the operation, a comment on it'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: CAM in the design's services"
