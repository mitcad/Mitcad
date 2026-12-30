#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/TextFieldKeys.cpp app/framework/TextFieldKeys.hpp app/platform/unix/KeyboardLayoutXkb.cpp
# check-all sources: tools/ui-scripts/altgr-text-fields.mitcad-ui tools/ui-scripts/altgr-text-fields.json
# AltGr's characters in text fields (mitcad#5457) through the real UI, the
# shared input script tools/ui-scripts/altgr-text-fields.mitcad-ui (also run
# by the Windows wrapper) on a design that mitcad-cli makes: AltGr+E of the
# system's German layout, on X11 a modifier of its own, types the euro sign
# into a panel's value field, a sketch text, a parameter's comment and the
# command search, and Ctrl+Alt+E in the 3D view still runs Quick Snapshot.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-altgr-text-fields-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-altgr-text-fields.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/altgr-text-fields.mitcad-ui
"$cli" run "$here/ui-scripts/altgr-text-fields.json" --save "$work/altgr.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/altgr.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the AltGr driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the AltGr driver failed'; exit 1; }
ui_expect_log 'TestDriver: done' "AltGr's characters typed in every text field, Ctrl+Alt+E still Quick Snapshot"
[ -s "$work/altgr_001.png" ] || ui_fail 'no altgr_001.png'
ui_finish "UI AltGr's characters in text fields"
