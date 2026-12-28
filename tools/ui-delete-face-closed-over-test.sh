#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/features/delete_face.rs app/commands/FaceCommands.cpp
# check-all sources: tools/ui-scripts/delete-face-closed-over.mitcad-ui tools/ui-scripts/delete-face-closed-over.json
# Delete Face of a region of a face split out by a sketch's circle, the
# sketch shown (mitcad#3795, cloud report #1384): the face around closes
# over the region, so the body keeps its shape. The preview's remark says
# so, Enter adds the feature, and the committed body's pick places list
# the top and no face of the region, with the sketch shown and hidden. The
# input script tools/ui-scripts/delete-face-closed-over.mitcad-ui on the
# design mitcad-cli makes from tools/ui-scripts/delete-face-closed-over.json,
# in the Floating and then the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-delete-face-closed-over-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-delete-face-closed-over.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/delete-face-closed-over.mitcad-ui
"$cli" run "$here/ui-scripts/delete-face-closed-over.json" --save "$work/delete-face-closed-over.mitcad" \
  > "$work/setup.log" 2>&1 || { cat "$work/setup.log" >&2; exit 1; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  export MITCAD_TEST_CHROME=$chrome
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/delete-face-closed-over.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the delete face driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "the disc deleted, closed over, the committed top picked ($chrome)"
done
ui_finish "UI Delete Face closed over by the face around"
