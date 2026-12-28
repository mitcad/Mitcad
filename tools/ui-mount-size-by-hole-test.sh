#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/MainWindowComponentOptions.cpp app/library/PlacingOptions.cpp
# check-all sources: app/library/MountFrames.cpp app/library/ComponentForm.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/files/MainWindowLibraries.cpp app/framework/CommandSession.cpp app/forms/ParameterForm.cpp
# check-all sources: core/model/src/document/mounts.rs core/model/src/document/mount_size.rs
# check-all sources: core/model/src/document/hole_way.rs core/model/src/thread_bore.rs core/model-api/src/mounts.rs
# check-all sources: tools/ui-scripts/mount-size-by-hole.mitcad-ui tools/ui-scripts/mount-size-by-hole.json
# check-all sources: tools/ui-scripts/mount-size-peg.json tools/cli
# Place Component's size follows the hole clicked (mitcad#6920) through the
# real UI, the input script tools/ui-scripts/mount-size-by-hole.mitcad-ui,
# with a library of one synthetic peg made here (mitcad-cli) and fetched
# from a local git repository: a click on a hole changes the card's Size, a
# second hole changes it again, a hole no size fits leaves it, a Size
# chosen by hand stays (on the card and in Insert from Library), By
# Diameter makes it follow again, and Place is one undo step. One app start.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its files stay in
# build/ui-mount-size-by-hole.* in a run by hand, for a look after a failure; a
# check's run has them in its temporary folder (TMPDIR), which goes with the test.
# Usage: tools/ui-mount-size-by-hole-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-mount-size-by-hole.XXXXXX") || exit 2
trap ui_cleanup EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-holes
g() { git -C "$lib" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }

"$cli" library init "$lib" --id test-holes --name "Test holes" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/mount-size-peg.json" --save "$work/peg.mitcad" \
  > "$work/peg.log" 2>&1 || { cat "$work/peg.log"; ui_fail 'mitcad-cli: the peg'; }
"$cli" library add "$lib" "$work/peg.mitcad" --id peg --name Peg --category pegs > /dev/null ||
  ui_fail 'library add peg'
g add -A
g commit -q -m 'Test design'
g tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
design=$work/mount-size-by-hole.mitcad
"$cli" run "$here/ui-scripts/mount-size-by-hole.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/mount-size-by-hole.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the size followed the holes until it was set by hand'
ui_finish "UI Place Component's size by the hole"
