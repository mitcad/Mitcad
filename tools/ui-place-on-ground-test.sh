#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/forms/ParameterForm.cpp app/library/PlacingOptions.cpp
# check-all sources: app/MainWindowComponentOptions.cpp app/framework/CommandSessionHover.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/mounts.rs core/model-api/src/mounts.rs
# check-all sources: core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/place-on-ground.mitcad-ui tools/ui-scripts/place-on-ground.json
# check-all sources: tools/ui-scripts/place-on-ground-bin.json
# Place Component on the origin's XY plane (mitcad#2868) through the real UI, the
# shared input script tools/ui-scripts/place-on-ground.mitcad-ui (also run
# by tools/ui-windows-place-on-ground-test.ps1 and
# tools/ui-macos-place-on-ground-test.sh), with a library of one synthetic
# configurable bin made here (mitcad-cli) and fetched from a local git
# repository, in an empty design: the card's options form shows every
# value whole, the bin is previewed at the origin before a pick and
# follows an option's change, a click where there is no geometry puts it
# on the origin's XY plane, and Place places it there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-place-on-ground-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-place-on-ground.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-ground
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the bin with its form and foot frame, tagged and fetched.
"$cli" library init "$lib" --id test-ground --name "Test ground" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/place-on-ground-bin.json" --save "$work/bin.mitcad" \
  > "$work/bin.log" 2>&1 || { cat "$work/bin.log"; ui_fail 'mitcad-cli: the bin'; }
"$cli" library add "$lib" "$work/bin.mitcad" --id bin --name Bin --designation Bin --category bins \
  > /dev/null || ui_fail 'library add bin'
grep -q '"kind": "foot"' "$lib/mitcad-library.json" || ui_fail 'library add wrote no foot frame'
g "$lib" add -A
g "$lib" commit -q -m 'Test design'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
"$cli" run "$here/ui-scripts/place-on-ground.json" --save "$work/place-on-ground.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/place-on-ground.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/place-on-ground.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the place on the ground driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the place on the ground driver failed'; exit 1; }
ui_expect_log 'Placing options form of test-ground/bin' "Place Component's card shows the bin's form"
ui_expect_log 'Parameter form layout: Width label ' "the form's layout at the card's width"
ui_expect_log 'no pick, shown at the origin' 'the bin previewed at the origin before a pick'
ui_expect_log 'Place Component Place On: 1 plane [plane xy]' "a click on the origin's XY plane picks it"
ui_expect_log 'by its frame foot on ' 'placed on the XY plane'
ui_expect_log 'TestDriver: done' 'the bin previewed, placed on the XY plane and kept as expected'
ui_finish 'UI place a component on the ground'
