#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamTemplateDialog.cpp app/cam/CamSavePlace.cpp app/browser/BrowserController.cpp
# check-all sources: core/model-cam/src/cam/templates.rs core/model-cam/src/document/cam/templates.rs
# check-all sources: tools/ui-scripts/cam-templates.mitcad-ui tools/ui-scripts/cam-templates.json
# CAM templates (C1, docs/cam.md "Templates"): an operation and a whole
# setup saved in the library; the operation inserted after itself (its
# tool the same) and, once the machine's T1 has changed, into the setup
# again (the tool made as T2); the setup template made a new setup
# (tools/ui-scripts/cam-templates.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh). UI_SHOTS=dir keeps the
# pictures of the panel and the player.
# Usage: tools/ui-cam-templates-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-templates.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
"$CLI" run "$here/ui-scripts/cam-templates.json" --save "$WORK/cam-templates.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
mkdir -p "$WORK/cam-library"
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
# A file of the library that cannot be read: the Insert dialog tells it.
mkdir -p "$WORK/cam-library/cam/templates"
echo '{not json' > "$WORK/cam-library/cam/templates/m-badbadbadbad.json"
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-templates.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-templates.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
[ -z "${UI_SHOTS:-}" ] || cp "$WORK"/*.png "$UI_SHOTS"/
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM templates driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "saved, planned and inserted"
ui_finish "UI CAM templates: saved, planned, inserted with the same and a made tool, a setup template made a setup"
