#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/library/MountFrames.cpp app/library/PlacingOptions.cpp
# check-all sources: app/MainWindowComponentOptions.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/document/mount_choice.rs core/model/src/document/mount_ends.rs
# check-all sources: core/model/src/document/mount_size.rs core/model/src/document/mounts.rs
# check-all sources: core/model/src/document/hole_way.rs core/model/src/thread_bore.rs core/model-api/src/mounts.rs
# check-all sources: tools/ui-scripts/mount-frame-choice.mitcad-ui tools/ui-scripts/mount-frame-choice.json
# check-all sources: tools/ui-scripts/mount-frame-choice-fitting.json tools/cli
# Place Component's Mount Frame on Automatic takes the end that fits
# (mitcad#7310) through the real UI, the input script
# tools/ui-scripts/mount-frame-choice.mitcad-ui, with a library of one
# synthetic fitting made here (mitcad-cli) and fetched from a local git
# repository: the pointer from a threaded hole's collar to a pipe's end and
# back turns the preview and changes the card's line; a click on the
# collar's outer edge goes into its hole by the threaded end; a frame by
# hand stays until Automatic; Place is one undo step; Shift + click on the
# pipe places by the press end. One app start.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its files stay in
# build/ui-mount-frame-choice.* in a run by hand, for a look after a failure; a
# check's run has them in its temporary folder (TMPDIR), which goes with the test.
# Usage: tools/ui-mount-frame-choice-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-mount-frame-choice.XXXXXX") || exit 2
trap ui_cleanup EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-fittings
g() { git -C "$lib" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }

"$cli" library init "$lib" --id test-fittings --name "Test fittings" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/mount-frame-choice-fitting.json" --save "$work/fitting.mitcad" \
  > "$work/fitting.log" 2>&1 || { cat "$work/fitting.log"; ui_fail 'mitcad-cli: the fitting'; }
"$cli" library add "$lib" "$work/fitting.mitcad" --id fitting --name Fitting --category fittings > /dev/null ||
  ui_fail 'library add fitting'
g add -A
g commit -q -m 'Test design'
g tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
design=$work/mount-frame-choice.mitcad
"$cli" run "$here/ui-scripts/mount-frame-choice.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/mount-frame-choice.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'each place got the end that fits it, a frame by hand stayed'
ui_finish "UI Place Component's frame that fits"
