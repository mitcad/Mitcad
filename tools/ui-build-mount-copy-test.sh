#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/build/BuildCatalog.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Command.hpp app/framework/CommandPresenter.hpp app/MainWindow.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-build core/model-api/src/build.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/build-mount-copy.mitcad-ui tools/ui-scripts/build-mount-copy.json
# check-all sources: tools/ui-scripts/build-mount-copy-screw.json
# check-all sources: tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-side-middle-library.json
# A reopened Mount Component copied to another profile with Shift + click
# on Mount (mitcad#7314) through the real UI, the input script tools/ui-
# scripts/build-mount-copy.mitcad-ui on a design that mitcad-cli makes with
# the side-middle test's synthetic profile and a screw of its own, both in
# a library fetched from a local git repository: a mount opened by its
# hole, its joint, its component and its Timeline cell; nothing changed
# until a side is confirmed, after Esc or on an end face too small; one
# bracket and a set of three with their screws copied to the second
# profile, the copy edited and undone, the source as it was. In the Docked
# layout, then in the Floating one (its own card with the default button).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-copy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount-copy.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the profile and the screw, tagged and fetched.
"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null || ui_fail 'library init'
mkdir -p "$lib/profiles"
"$cli" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; }
cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json"
"$cli" run "$here/ui-scripts/build-mount-copy-screw.json" --save "$work/screw.mitcad" \
  > "$work/screw.log" 2>&1 || { cat "$work/screw.log"; ui_fail 'mitcad-cli: the screw'; }
"$cli" library add "$lib" "$work/screw.mitcad" --id test-screw --name "Test screw" --designation "Test screw" \
  --category screws > /dev/null || ui_fail 'library add test-screw'
g "$lib" add -A
g "$lib" commit -q -m 'Test parts'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'

# The design: two profiles, a bracket and a set of three mounted on one.
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-copy.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-mount-copy.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-copy.mitcad-ui
ui_start_display

# run <layout>: the input script in one layout, on its own copy of the
# design.
run() {
  local layout=$1
  cp "$work/build-mount-copy.mitcad" "$work/build-mount-copy-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/build-mount-copy-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "mount copy driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Panel Mount Component OK Shift-clicked' "Shift + click on Mount in the edit was taken ($layout)"
  ui_expect_log 'next, 1 along the side' "a bracket's copy asked for its side ($layout)"
  ui_expect_log 'next, 3 along the side' "a set's copy asked for its side ($layout)"
  ui_expect_log 'TestDriver: done' "a bracket and a set of three copied to a second profile ($layout)"
}

if ui_layout_part docked; then
  run docked
fi
run floating
ui_finish 'UI Mount Component copied from its edit'
