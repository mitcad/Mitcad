#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp app/MainWindow.cpp
# check-all sources: app/view/NavigationBar.cpp app/framework/NavigationBarPins.cpp app/view/ViewTurntable.cpp
# check-all sources: tools/ui-scripts/nav-bar-search-pin.mitcad-ui tools/ui-scripts/nav-bar-search-pin-restart.mitcad-ui
# check-all sources: tools/ui-scripts/turntable.json app/framework/TestDriver.cpp
# Turntable pinned to the navigation bar from the command search
# (mitcad#3858, GitHub mitcad/Mitcad#1298) through the real UI, in the
# Floating and then the Docked layout, each with settings of its own whose
# saved pins leave Turntable out (navigationBarPins "inspect.measure,
# solid.parameters", as a profile that changed its pins before Turntable
# was pinned by default):
#   1. tools/ui-scripts/nav-bar-search-pin.mitcad-ui: the bar without
#      Turntable; the search result's Pin to Navigation Bar puts it after
#      the saved pins; its button and View › Turntable are the same toggle.
#      The pins are saved as "inspect.measure,solid.parameters,view.turntable".
#   2. Restarted, tools/ui-scripts/nav-bar-search-pin-restart.mitcad-ui:
#      the three pins read back, the button still turns the view; the
#      result's Unpin from Navigation Bar takes Turntable off again. The
#      pins are saved as "inspect.measure,solid.parameters".
# The Windows counterpart is tools/ui-windows-nav-bar-search-pin-test.ps1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-nav-bar-search-pin-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-nav-bar-search-pin.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
"$cli" run "$here/ui-scripts/turntable.json" --save "$work/turntable.mitcad" || exit 1
ui_start_display
settings_root=$XDG_CONFIG_HOME

# pins_saved "ids" description: the settings' navigationBarPins is the ids.
pins_saved() {
  local conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf value="<none>"
  if grep -q '^navigationBarPins=' "$conf" 2> /dev/null; then
    value=$(sed -n 's/^navigationBarPins=//p' "$conf" | tail -1 | tr -d '" ')
  fi
  [ "$value" = "$1" ] || ui_fail "$2: navigationBarPins is '$value', not '$1'"
  echo "ok   $2: navigationBarPins '$1'"
}

# run_script chrome script description: the app on the design with the
# shared steps of `script`, until the driver ends.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  cp "$work/turntable.mitcad" "$work/run-$1.mitcad" || { ui_fail 'the design could not be copied'; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/run-$1.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out ($3)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the driver failed ($3)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: $3: every step of the script"
}

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== Turntable pinned from the command search ($chrome)"
  # Settings of the round's own, with saved pins that leave Turntable out.
  export XDG_CONFIG_HOME=$settings_root/$chrome
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  printf '[General]\nnavigationBarPins=inspect.measure, solid.parameters\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  run_script "$chrome" nav-bar-search-pin.mitcad-ui 'pinned from the search'
  ui_expect_log 'Pinned to navigation bar: Turntable' "$chrome: Turntable pinned from the search"
  pins_saved "inspect.measure,solid.parameters,view.turntable" "$chrome: Turntable saved after the other pins"
  run_script "$chrome" nav-bar-search-pin-restart.mitcad-ui 'restarted and unpinned from the search'
  ui_expect_log 'Unpinned from navigation bar: Turntable' "$chrome: Turntable unpinned from the search"
  pins_saved "inspect.measure,solid.parameters" "$chrome: the other pins kept"
done
ui_finish 'UI navigation bar pin from the command search'
