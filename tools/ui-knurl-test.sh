#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/KnurlCommands.cpp core/model/src/features/knurl.rs geometry/src/knurl.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/knurl.mitcad-ui tools/ui-scripts/knurl.json
# Knurl (mitcad#4614) through the real UI: the shared input script
# tools/ui-scripts/knurl.mitcad-ui (also run by
# tools/ui-windows-knurl-test.ps1 and tools/ui-macos-knurl-test.sh) on a
# design that mitcad-cli makes (tools/ui-scripts/knurl.json). A shaft's side knurled, the teeth said, then edited from the timeline.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-knurl-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-knurl.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/knurl.mitcad-ui
design=$work/knurl.mitcad
"$cli" run "$here/ui-scripts/knurl.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'knurl driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added knurl \(Crossed, Raised Points \(RGE\)\)' 'the knurl was added'
ui_expect_log 'TestDriver: done' 'Knurl (mitcad#4614): every step of the script'
ui_finish 'UI knurl'
