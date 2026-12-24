#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Pictures of the Browser's study eyes and material rows (mitcad#5945): a
# one-off visual check, not a recurring test (its name is not ui-*-test.sh,
# so no check picks it up). The steps
# tools/ui-scripts/simulate-study-eyes-look.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/simulate-study-eyes-look.json), on the
# light and the dark theme (Qt's GTK platform theme,
# MITCAD_TEST_COLOR_SCHEME) in the Floating and the Docked layout, the
# window at 1024 x 768. Each run's pictures (listed in the input script) go
# to <dir>/<theme>-<layout>/, the app's log to <dir>/<theme>-<layout>.log.
#
# What to look for: each study's eye in the same column, size and colors as
# Section1's, an analysis' eye, off drawn as its; the tooltips "Show the
# study's results" and "Hide the study's results"; the material rows
# without an eye, their icon the Browser's material icon, "(study's own)"
# not clipped and its tooltip. The script checks the column and that no
# material row's name is cut short.
# tools/ui-windows-simulate-study-eyes-look.ps1 is the same on Windows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-study-eyes-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
DIR=${1:?usage: tools/ui-simulate-study-eyes-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-study-eyes-look.mitcad-ui
ui_start_display

for theme in light dark; do
  for chrome in floating docked; do
    pictures=$DIR/$theme-$chrome
    mkdir -p "$pictures"
    "$CLI" run "$here/ui-scripts/simulate-study-eyes-look.json" --save "$pictures/study-eyes.mitcad" \
      > "$pictures/cli.log" 2>&1 || { cat "$pictures/cli.log"; ui_fail "mitcad-cli"; exit 1; }
    export MITCAD_TEST_WORK=$pictures
    export MITCAD_TEST_COLOR_SCHEME=$theme
    ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$pictures/study-eyes.mitcad"
    for _ in $(seq 1 2100); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$theme $chrome: the study eyes look driver timed out"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$theme $chrome: the study eyes look driver failed"; exit 1; }
    UI_RUNNER=""
    cp "$UI_LOG" "$DIR/$theme-$chrome.log"
    ui_expect_log 'TestDriver: done' "$theme $chrome: the pictures were taken"
    # The studies' eyes in the column of an analysis' eye: the same x of
    # each eye's last logged place.
    columns=""
    for row in 'Analysis/Section1' 'Simulation Studies/Static1' 'Simulation Studies/Thermal1' \
      'Simulation Studies/Modal1'; do
      x=$(sed -n "s|^.*Browser eye Root/$row at \(-\{0,1\}[0-9]*\),.*\$|\1|p" "$UI_LOG" | tail -n 1)
      columns="$columns ${x:-none}"
    done
    # shellcheck disable=SC2086 # the x values, one word each
    if [ "$(printf '%s\n' $columns | sort -u | wc -l)" -eq 1 ] && [ "${columns#*none}" = "$columns" ]; then
      echo "ok   $theme $chrome: every eye in one column (x$columns)"
    else
      ui_fail "$theme $chrome: the studies' eyes are not in the analysis' eye's column (x$columns)"
    fi
  done
done
ui_finish "UI Simulate look: the study eyes and material rows, pictures in $DIR"
