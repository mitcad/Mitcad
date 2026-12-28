#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Preferences' pages for a look review (mitcad#5812): a one-off visual
# check, not a recurring test (its name is not ui-*-test.sh, so no check
# picks it up). tools/ui-scripts/preferences-pages-look.mitcad-ui saves a
# picture of the window on every page in the Floating and the Docked
# layout, each in the light and the dark theme (Preferences' Theme):
#   <dir>/<layout>-<theme>/preferences-<number>-<page>.png
# The app's log as <dir>/<layout>-<theme>/look.log.
#
# What to look for: each page's rows whole and aligned, its texts and
# controls readable in both themes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preferences-pages-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
dir=${1:?usage: tools/ui-preferences-pages-look.sh <dir>}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-pages-look.mitcad-ui
ui_start_display
for run in floating-light docked-light floating-dark docked-dark; do
  chrome=${run%-*}
  theme=${run#*-}
  echo "--- the $chrome layout, the $theme theme"
  mkdir -p "$UI_CONFIG/Mitcad" "$dir/$run"
  printf '[appearance]\ntheme=%s\n\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  export MITCAD_TEST_LOOK_DIR=$dir/$run
  ui_start_app --ui=qt --no-mcp --chrome="$chrome"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "preferences pages look driver timed out ($run)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the pages' pictures saved ($run)"
  cp -f "$UI_LOG" "$dir/$run/look.log"
done
ui_finish "Preferences' pages: look pictures in $dir"
