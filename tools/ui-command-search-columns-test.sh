#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp
# check-all sources: app/framework/CommandSearchPlace.cpp app/framework/CommandSearchPlace.hpp
# check-all sources: tools/ui-scripts/command-search-columns.mitcad-ui tools/ui-scripts/turntable.json
# check-all sources: app/framework/TestDriverWidgets.cpp
# The command search's columns and width (mitcad#4112, GitHub
# mitcad/Mitcad#1433) through the real UI, in the Floating and then the
# Docked layout, each with settings of its own, the shared steps of
# tools/ui-scripts/command-search-columns.mitcad-ui: at the default width
# "construc", "prefe" and "prefer" show every listed name whole with a long
# place elided; the popup's right edge dragged 100 px wider makes it 620 px
# wide, kept in the settings (commandSearch/width) for the next opening of
# Command Search and of Recent Commands.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-command-search-columns-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-command-search-columns.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/command-search-columns.mitcad-ui
"$cli" run "$here/ui-scripts/turntable.json" --save "$work/turntable.mitcad" || exit 1
ui_start_display
settings_root=$XDG_CONFIG_HOME

# width_saved px description: the settings' commandSearch/width is px.
width_saved() {
  local conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf value="<none>"
  if [ -f "$conf" ]; then
    value=$(sed -n '/^\[commandSearch\]$/,/^\[/s/^width=//p' "$conf" | tail -1)
    value=${value:-<none>}
  fi
  [ "$value" = "$1" ] || ui_fail "$2: commandSearch/width is '$value', not '$1'"
  echo "ok   $2: commandSearch/width $1"
}

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== Command search columns and width ($chrome)"
  export XDG_CONFIG_HOME=$settings_root/$chrome
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  cp "$work/turntable.mitcad" "$work/run-$chrome.mitcad" || { ui_fail 'the design could not be copied'; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/run-$chrome.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Command search width: 620 px' "$chrome: the edge dragged to 620 px"
  ui_expect_log 'TestDriver: done' "$chrome: names whole, the width kept for Command Search and Recent Commands"
  width_saved 620 "$chrome: the width kept in the settings"
done
ui_finish 'UI command search columns and width'
