#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_hidden_bodies.rs core/model-api/src/drawings.rs
# check-all sources: core/model-api/src/drawing_annotations.rs core/model/src/drawing/def.rs
# check-all sources: tools/ui-scripts/drawing-hide-bodies.mitcad-ui tools/ui-scripts/drawing-hide-bodies.json
# Hide Body, Hide Component and Show Hidden in a drawing view's menu
# (mitcad#6258) through the real UI, the shared input script
# tools/ui-scripts/drawing-hide-bodies.mitcad-ui (also run by
# tools/ui-windows-drawing-hide-bodies-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-hide-bodies.json: a plate and
# a pin in a base view with two projected views): the pin hidden in the
# view clicked, in all the others and in all, shown again by its name and
# by Show All, one undo step each; the plate's body hidden alone; both
# bodies hidden by their edges picked with Ctrl+click (mitcad#6394).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-hide-bodies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-hide-bodies.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-hide-bodies.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-hide-bodies.json" --save "$work/pin.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pin.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hide bodies driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing body under the pointer: ' 'the menu found the body under the pointer'
ui_expect_log '"in_views":"others"' 'the pin hidden in all other views'
ui_expect_log 'TestDriver: done' 'a component and a body hidden in views and shown again'
ui_finish 'UI drawing hide bodies in views'
