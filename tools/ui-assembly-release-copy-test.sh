#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model/src/document/assembly_policy.rs core/model/src/policy.rs
# check-all sources: core/model/src/features/component_pattern.rs core/model-api/src/assembly_policy.rs
# check-all sources: tools/ui-scripts/assembly-release-copy.mitcad-ui tools/ui-scripts/assembly-release-copy.json
# check-all sources: tools/ui-scripts/assembly-release-copy-check.json
# An assembly's datums and patterns of components through the real UI
# (mitcad#3657): the input script
# tools/ui-scripts/assembly-release-copy.mitcad-ui on the design mitcad-cli
# makes from tools/ui-scripts/assembly-release-copy.json, a root with the
# Assembly policy holding a 2 x 3 pattern of a component and an axis on
# another component's planes. Release from Pattern on a copy's Browser row
# and Freeze in Place on the axis's timeline row, each one undo step; the
# saved design is opened again by mitcad-cli
# (tools/ui-scripts/assembly-release-copy-check.json): the copy released
# and in place, the axis fixed, and both kept when the other component is
# deleted.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-assembly-release-copy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-assembly-release-copy.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/assembly-release-copy.json" --save "$work/assembly-release-copy.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/assembly-release-copy.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/assembly-release-copy.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "assembly release copy driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Release from Pattern of Part:' "a copy released from the pattern"
ui_expect_log 'Freeze in Place of Axis' "the axis frozen in place"
ui_expect_log 'TestDriver: done' "release and freeze"
"$cli" run "$here/ui-scripts/assembly-release-copy-check.json" --open "$work/assembly-release-copy.mitcad" \
  > "$work/check.log" 2>&1 || { cat "$work/check.log"; ui_fail "the saved design"; exit 1; }
echo "ok   saved: the copy released and in place, the axis fixed, both kept without Hub"
ui_finish 'UI release a pattern copy and freeze a datum in an assembly'
