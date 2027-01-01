#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/Command.hpp app/view/PickList.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/browser.rs core/model/src/features/edge_frame.rs
# check-all sources: core/model-build core/model-api/src/build.rs
# check-all sources: tools/ui-scripts/build-line-align-reported.mitcad-ui
# Profile's Align picked at the preview's points along sketch lines
# (mitcad#7752) on the reported design of cloud report 2683, when the
# private test files have it (MITCAD_MITCAD_REPORTED, cloud-2683/; never
# committed; the test skipped without it), its archive and design found by
# their content ids: the input script
# tools/ui-scripts/build-line-align-reported.mitcad-ui. In the Floating
# layout at the reporter's scale, 150 percent, and in the Docked layout at
# the normal scale.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-line-align-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-line-align-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1 MITCAD_LIBRARIES_DIR=$work/cache

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2683/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 1fab0658 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2683)"
  exit 77
fi
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
reported=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = fecbdcb1 ] && { reported=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$reported" ] || { ui_fail 'the reported archive holds no design fecbdcb1'; exit 1; }

export MITCAD_TEST_INPUT=$here/ui-scripts/build-line-align-reported.mitcad-ui
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  if [ "$layout" = floating ]; then
    # The screen in device pixels (UI_SCALE stays 1), the ratio Qt's.
    unset MITCAD_USER_QT_SCALE_FACTOR
    export QT_SCALE_FACTOR=1.5 UI_SCREEN_WIDTH=2400 UI_SCREEN_HEIGHT=1500
  fi
  echo "=== $layout"
  ui_start_display
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$reported"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the align driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'BUILD profile align picked in the view: left_below' "$layout: a click on a point chose its alignment"
  ui_expect_log 'Pick list chose Profile lines_align.6' "$layout: a held press listed the points at one place"
  ui_expect_log 'TestDriver: done' "$layout: placed as picked, the sketches shown until hidden"
done
ui_finish 'UI Align picked on the reported design'
