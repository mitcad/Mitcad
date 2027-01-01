#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/PlaceInputs.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp app/MainWindowNoticeHover.cpp
# check-all sources: core/model-build/src/mount.rs core/model-build/src/mount_face.rs core/model/src/face_outline.rs
# check-all sources: core/model/src/document/target_face.rs core/model-api/src/build.rs tools/cli
# check-all sources: core/model/src/features/joint_place.rs core/model/src/features/place_at.rs
# check-all sources: tools/ui-scripts/build-mount-face.mitcad-ui tools/ui-scripts/build-mount-face.json
# check-all sources: tools/ui-scripts/build-mount-face-base.json
# Mount Component on a flat face of any body (mitcad#6892) through the real
# UI, the input script tools/ui-scripts/build-mount-face.mitcad-ui on a
# design made here with mitcad-cli: a face clicked, a distance typed in the
# panel and one in the view, another edge clicked for a reference
# (mitcad#7709), the angle, a hole past the edge that turns Mount off with
# its reason, the middle snapped to, Mount, a double-click to edit, Undo;
# four threaded and four plain holes that are there snapped to; Holes In
# shown for a plate placed twice and hidden for one placed once; a linked
# plate machined in the assembly.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-face-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount-face.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

"$cli" run "$here/ui-scripts/build-mount-face-base.json" --save "$work/base.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the linked plate'; }
sed "s|BASE_FILE|$work/base.mitcad|g" "$here/ui-scripts/build-mount-face.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-mount-face.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-face.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-mount-face.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'mount on a face driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'on a flat face, measured from edges' 'a click on a face is measured from its edges'
ui_expect_log 'measured from another edge' 'a click on another edge of the face makes it a reference'
ui_expect_log 'on a flat face, measured from middle' 'the middle of the face snapped to'
ui_expect_log 'on a flat face, measured from existing' 'the holes that are there snapped to'
ui_expect_log 'mounted, 4 hole(s), 0 hardware' 'the bracket mounted with its four holes'
ui_expect_log 'TestDriver: done' 'Mount Component on a flat face'
ui_finish 'UI Mount Component on a flat face'
