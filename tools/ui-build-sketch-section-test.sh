#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildCatalog.cpp app/framework/Selection.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/build core/model/src/features/derived_part.rs core/model-build
# check-all sources: core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-sketch-section.mitcad-ui tools/ui-scripts/build-sketch-section.json
# Profile's Custom Sketch Profile (mitcad#5762, GitHub #1807) through the
# real UI, the input script tools/ui-scripts/build-sketch-section.mitcad-ui,
# with no library at all: a design of an angle of unequal legs drawn in a
# sketch and a sketch of two lines (mitcad-cli). Profile, Custom Sketch
# Profile on, the angle's region clicked as the Section, Enter: the angle
# placed 1000 mm long; then Method Along sketch lines on the two lines: the
# same section on each.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-sketch-section-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-build-sketch-section.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# No library: an empty cache of its own.
export MITCAD_LIBRARIES_DIR=$work/cache

# The design: the angle and the two lines.
"$cli" run "$here/ui-scripts/build-sketch-section.json" --save "$work/build-sketch-section.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/build-sketch-section.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-sketch-section.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Custom Sketch Profile driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'BUILD profile: Custom Sketch Profile on' 'Custom Sketch Profile turned on'
ui_expect_log 'BUILD profile section: ' 'the region picked as the section'
ui_expect_log 'profile(s) along sketch lines' 'the section along the sketch lines'
ui_expect_log 'TestDriver: done' 'Custom Sketch Profile placed by Enter and along sketch lines'
ui_finish 'UI Custom Sketch Profile'
