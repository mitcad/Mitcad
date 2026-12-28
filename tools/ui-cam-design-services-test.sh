#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserControllerCam.cpp app/browser/BrowserPanel.cpp app/browser/CamRows.cpp
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependencyRows.cpp app/MainWindowComments.cpp
# check-all sources: app/files/VersionHistory.cpp app/files/VersionComparison.cpp app/files/MainWindowVersions.cpp
# check-all sources: core/model-diff/src/cam core/model-diff/src/cam.rs core/model/src/cam core/model/src/document/comments.rs
# check-all sources: core/model/src/document/comments_cam.rs core/model-commands/src/document/dependencies.rs core/model-commands/src/document/dependencies tools/cli
# check-all sources: tools/ui-scripts/cam-design-services.mitcad-ui tools/ui-scripts/cam-design-services.json
# The CAM in the design's services (mitcad#7223; docs/cam.md "In the
# design's services"), the input script
# tools/ui-scripts/cam-design-services.mitcad-ui on a setup with a pocket
# of a sketch (tools/ui-scripts/cam-design-services.json): the pocket's feed
# changed and its two versions compared in Version History, where a click on
# the pocket selects its row; Dependencies… from the sketch to the pocket
# and back; a comment on the pocket, its mark on the pocket's row, a click
# on it in the Comments panel and Resolve.
#
# Runs headless on Xvfb (see ui-test-lib.sh); HOME and git's configuration
# are the test's own.
# Usage: tools/ui-cam-design-services-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Outside the checkout: Save to Project offers the design's own folder only
# when that is in no git repository (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cam-design-services.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME" "$work/shop"
# Without a user: the script types the author.
: > "$work/gitconfig"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
export MITCAD_PROJECTS_DIR=$work/projects
export MITCAD_TEST_WORK=$work/shop
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-design-services.mitcad-ui
"$cli" run "$here/ui-scripts/cam-design-services.json" --save "$work/shop/plate.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/shop/plate.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM in the design's services: the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Version History selects Pocket 1: in the Browser' "a changed feed compared, a click on its operation"
ui_expect_log 'Browser comment marks: Root/CAM/Setup 1/Pocket 1' "the commented operation's row marked"
ui_expect_log 'Comment target shown: C1: Pocket 1 (in the Browser)' "a click on the comment selects the operation"
ui_expect_log 'TestDriver: done' "versions compared, Dependencies… from the sketch to the operation, a comment on it"
ui_finish "UI CAM in the design's services"
