#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/platform/macos/AccessibilityGuard.mm app/platform/macos/AccessibilityRead.mm app/tests/ax_walk.cpp
# check-all sources: app/framework/TestDriverChrome.cpp tools/ui-scripts/macos-accessibility-client.mitcad-ui
# check-all sources: tools/ui-scripts/autoselect-after-sketching.json
# Another program reading the window through macOS' accessibility interface
# during Finish Sketch, Extrude and the view turns (mitcad#7362, GitHub
# mitcad/Mitcad#2029): tools/ui-scripts/macos-accessibility-client.mitcad-ui,
# Floating and Docked. The native elements are read in the application's own
# process, which needs no permission; the client in a process of its own
# (mitcad-ax-walk) needs the Accessibility permission of System Settings.
# Without it that part reads nothing and says so; with
# MITCAD_UI_REQUIRE_AX_CLIENT=1 that is a failure.
# Usage: tools/ui-macos-accessibility-client-test.sh <app> <mitcad-cli> <mitcad-ax-walk> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 4 ]; then
  echo 'usage: ui-macos-accessibility-client-test.sh <app> <cli> <ax client> <output>' >&2
  exit 2
fi
ui_init "$1" "$4"
cli=$2
export MITCAD_TEST_AX_CLIENT=$3
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
echo "macOS $(sw_vers -productVersion) $(uname -m)"
for layout in floating docked; do
  design=$MITCAD_TEST_WORK/accessibility-client-$layout.mitcad
  "$cli" run "$here/ui-scripts/autoselect-after-sketching.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
    { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run autoselect-after-sketching.json' >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/macos-accessibility-client.mitcad-ui \
    ui_run_app "accessibility-client-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  grep -E '^(Accessibility elements guarded|Native accessibility|AX client): ' "$UI_LOG_FILE" || true
  ui_expect_log '^Accessibility elements guarded: Qt ' "$layout: Qt's native elements corrected"
  ui_expect_log '^Native accessibility: [1-9][0-9]* elements, [1-9][0-9]* lists, [1-9]' \
    "$layout: a list answered its selected items"
  ui_expect_log '^Native accessibility: .*, [1-9][0-9]* of them gone$' "$layout: elements that are gone were asked"
  ui_expect_log '^TestDriver: done' "$layout: the reported steps ran without and with a client"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed step"
  if grep -q '^AX client: not permitted' "$UI_LOG_FILE"; then
    if [ "${MITCAD_UI_REQUIRE_AX_CLIENT:-0}" = 1 ]; then
      ui_fail "$layout: the client in its own process may not read (System Settings, Privacy & Security, Accessibility)"
    else
      echo "note: $layout: the client in its own process may not read (System Settings, Privacy & Security," \
        "Accessibility): the window was read in the application's process only"
    fi
  else
    ui_expect_log '^AX client: [1-9][0-9]* passes, [1-9]' "$layout: the client in its own process read all along"
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the window read by an accessibility client while modeling'
