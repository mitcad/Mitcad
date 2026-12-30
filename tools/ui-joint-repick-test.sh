#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionPicks.cpp app/framework/Command.hpp app/files/MainWindowLinks.cpp
# check-all sources: core/model/src/joints.rs core/model/src/document/linked_faces.rs
# check-all sources: core/model/src/document/linked_faces tools/cli
# check-all sources: tools/ui-scripts/joint-repick.mitcad-ui tools/ui-scripts/joint-repick-design.py
# A joint's broken origin given another edge by a plain click (mitcad#7366,
# GitHub mitcad/Mitcad#2034), in the Floating and the Docked layout
# (tools/ui-scripts/joint-repick.mitcad-ui on the design that
# tools/ui-scripts/joint-repick-design.py makes): Origin B on a body that a
# linked design no longer has, and Origin A on an edge it no longer has, by
# Edit and by Re-attach…; Cancel, OK, Undo and Redo; the joints and the link
# between them keep their ids and settings in the saved design.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-repick-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-repick.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The test reads logged lines and values, never the view's pixels, and moves
# the camera at once (as tools/ui-joint-face-offsets-test.sh).
export MITCAD_VIEWPORT_AA=off
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  python3 "$here/ui-scripts/joint-repick-design.py" make "$cli" "$MITCAD_TEST_WORK" ||
    { ui_fail "the design was not made ($layout)"; exit 1; }
  export MITCAD_TEST_INPUT=$here/ui-scripts/joint-repick.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/holder.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "joint repick driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: both broken origins picked again by a plain click"
  python3 "$here/ui-scripts/joint-repick-design.py" check "$cli" "$MITCAD_TEST_WORK" ||
    { ui_fail "the saved design ($layout)"; exit 1; }
done
ui_finish 'UI joint repick'
