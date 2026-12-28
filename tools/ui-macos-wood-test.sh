#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-wood-lib.sh
# The woodworking UI tests (mitcad#2604, mitcad#3737) in the Qt frontend on
# macOS: the input script tools/ui-scripts/<name>.mitcad-ui that the Linux
# test runs (tools/ui-<name>-test.sh; each script's header says what it
# does) on the same design, made by tools/ui-wood-lib.sh with mitcad-cli:
# casework, casework-hardware (with a library of a synthetic cup hinge and
# drawer slide fetched from a local git repository), wood-joint,
# wood-joint-members, wood-joint-panels, panel-grain-banding,
# panel-grain-view, wood-shop-drawings, router-edge (the demo block),
# cam-router-edge, wood-materials, timber-cut-list and european-materials.
# Each is registered by
# cmake/ui-tests/macos/ui-macos-<name>.cmake.
# Usage: bash tools/ui-macos-wood-test.sh <name> <app> <mitcad-cli> <out directory>
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
# shellcheck source=tools/ui-wood-lib.sh
. "$here/ui-wood-lib.sh"
if [ $# != 4 ]; then
  echo "usage: $0 <name> <app> <mitcad-cli> <out directory>" >&2
  exit 2
fi
name=$1
ui_init "$2" "$4"
UI_TIMEOUT=600
export MITCAD_NO_UPDATE_CHECK=1
work=$UI_OUT/files
# A run before this one left its library and designs there.
rm -rf -- "${UI_OUT:?}/files"
if ! wood_fixture "$name" "$work" "$3"; then
  cat "$work/fixture.log" >&2
  echo "FAIL: the design of $name was not made; evidence in $UI_OUT"
  exit 1
fi
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=$WOOD_STEP_MS
MITCAD_TEST_INPUT=$here/ui-scripts/$name.mitcad-ui ui_run_app "$name" \
  --ui=qt --no-recovery --no-mcp --no-native-dialogs "${WOOD_ARGS[@]}"
ui_expect_log '^TestDriver: done' "every step of tools/ui-scripts/$name.mitcad-ui"
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: woodworking $name; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: woodworking $name"
