#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Pictures of the ways of joining profiles (mitcad#7472,
# app/command-notes/build-connections.md): a visual check, not a recurring
# test (its name is not ui-*-test.sh, so no check picks it up). On the
# profiles of the generated parts library in the folder
# MITCAD_PROFILES_LIBRARY, with this source tree's connections (the library
# tools/cli/build-connections-test.py makes):
#   <dir>/files/pictures/<connection>.png   each connection on two pieces of
#                       its profile, as the library's generator pictures it
# and in the light and the dark colour scheme (Qt's GTK platform theme), as
# <dir>/<scheme>-<name>.png:
#   panel-none, panel   Profile with Connection at None and at Standard
#   picker              the component picker with the connections
#   preview             the window, the connection previewed at both ends
#   connector           Connector on a junction joined already
#   connector-picker    its picker, None first
#   cut-list            the Cut List with the ends' codes
# The app's logs are <dir>/<scheme>.log.
#
# What to look for: in each connection's picture the connector, its screw
# and the holes of both profiles inside the glass, the head in the slot or on
# its floor; in the panels the Connection tile like Component's, below the
# placement, nothing cut; in the picker each tile with its picture; in the
# preview the parts at both ends and the holes outlined.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: MITCAD_PROFILES_LIBRARY=<folder> tools/ui-build-connections-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
DIR=${1:?usage: tools/ui-build-connections-look.sh <dir>}
: "${MITCAD_PROFILES_LIBRARY:?the generated parts library in a folder}"
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
python3 "$here/cli/build-connections-test.py" --cli "$CLI" --libraries "$here/libraries" \
  --work "$DIR/files" --pictures || ui_fail 'the connections were not pictured'
export MITCAD_LIBRARIES_DIR=$DIR/files/cache
export MITCAD_TEST_WORK=$DIR
export MITCAD_TEST_INPUT=$here/ui-scripts/build-connections-look.mitcad-ui
# The palettes of Qt's GTK platform theme: the generic one has no dark scheme
# (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
ui_start_display
for scheme in light dark; do
  MITCAD_TEST_COLOR_SCHEME=$scheme CONNECTIONS_LOOK=$scheme \
    ui_start_app --ui=qt --chrome=floating --no-mcp --no-native-dialogs --open "$DIR/files/look.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  cp -f "$UI_LOG" "$DIR/$scheme.log"
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "connections look driver timed out ($scheme)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$scheme: the pictures were taken"
done
ui_finish "Connections look pictures in $DIR"
