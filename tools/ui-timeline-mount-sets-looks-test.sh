#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-mount-sets-looks-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MountCard.cpp
# check-all sources: app/browser/MountRows.cpp app/browser/BrowserController.cpp app/browser/FeatureStatus.cpp
# check-all sources: core/model-build/src/mount_sets.rs tools/cli tools/ui-scripts/build-mount.json
# check-all sources: tools/ui-scripts/timeline-mount-sets-looks.mitcad-ui
# Pictures of the timeline's cell for the mounts of one operation
# (mitcad#7328), for a look review against docs/ui-conventions.md: five
# mounts of a set folded and open in the strip and in the History list, and
# the list on hover with one component open, in the Floating and the Docked
# layout (an app start each), light and dark (switched in the script with
# Qt's GTK platform theme):
#   <layout>-<scheme>-{strip-folded,hover,strip-open,list-folded,list-open}.png
# in ui-timeline-mount-sets-looks of MITCAD_UI_LOG_DIR when that is given,
# else in the test's work folder. The input script,
# tools/ui-scripts/timeline-mount-sets-looks.mitcad-ui, checks what is
# shown; here each picture is there and the two schemes' differ.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-mount-sets-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timeline-mount-sets-looks.XXXXXX") || exit 2
trap ui_cleanup EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

"$cli" library init "$lib" --id test-profiles --name "Test profiles" --license MIT > /dev/null || ui_fail 'library init'
mkdir -p "$lib/profiles"
"$cli" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" \
  > "$work/profile.log" 2>&1 || { cat "$work/profile.log"; ui_fail 'mitcad-cli: the profile'; }
cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json"
g "$lib" add -A
g "$lib" commit -q -m 'Test part'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" > /dev/null || ui_fail 'library fetch'
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount.json" > "$work/design.json"
"$cli" run "$work/design.json" --save "$work/build-mount.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

pictures=$work
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  pictures=$MITCAD_UI_LOG_DIR/ui-timeline-mount-sets-looks
  mkdir -p "$pictures"
fi
started=$work/started.stamp
touch "$started"
export MITCAD_TEST_WORK=$pictures
export MITCAD_TEST_INPUT=$here/ui-scripts/timeline-mount-sets-looks.mitcad-ui
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  # Each start with the strip, as the settings of a new user have it.
  export XDG_CONFIG_HOME=$UI_CONFIG/$layout MITCAD_TEST_LAYOUT=$layout
  mkdir -p "$XDG_CONFIG_HOME"
  ui_start_app --ui=qt "--chrome=$layout" --no-mcp --no-native-dialogs --open "$work/build-mount.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($layout)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "a set of mounts folded and open in the $layout layout"
done
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  for picture in strip-folded hover strip-open list-folded list-open; do
    for scheme in light dark; do
      file=$pictures/$layout-$scheme-$picture.png
      { [ -s "$file" ] && [ "$file" -nt "$started" ]; } || { ui_fail "no picture $layout-$scheme-$picture.png"; exit 1; }
      echo "ok   $file"
    done
    if cmp -s "$pictures/$layout-light-$picture.png" "$pictures/$layout-dark-$picture.png"; then
      ui_fail "$layout-dark-$picture.png is the light picture"
      exit 1
    fi
  done
done
ui_finish "UI pictures of the timeline's mounts of one operation"
