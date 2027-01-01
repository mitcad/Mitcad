#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/Connections.cpp app/build/BuildCatalog.cpp
# check-all sources: app/build/BuildLists.cpp app/build/CutListTables.cpp app/library/PartPicker.cpp
# check-all sources: app/library/JunctionParts.cpp app/library/EmptyList.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/build core/model-build core/model-api/src/build.rs
# check-all sources: core/model-api/src/build_connections.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-build-connections-fixture.sh tools/ui-scripts/build-connections.mitcad-ui
# check-all sources: tools/ui-scripts/build-connections.json tools/ui-scripts/build-connections-library.json
# check-all sources: tools/ui-scripts/build-connections-profile.json tools/ui-scripts/build-connections-screw.json
# check-all sources: tools/ui-scripts/build-connections-plate.json
# Profiles joined as they are placed, and joined another way afterwards
# (mitcad#7472), through the real UI: the shared input script
# tools/ui-scripts/build-connections.mitcad-ui (also run by
# tools/ui-windows-build-connections-test.ps1 and
# tools/ui-macos-build-connections-test.sh), with a library of a synthetic
# profile with a core bore, a screw, a plate and two connections, and a plate
# and a connection for another slot system, made here (mitcad-cli; no
# supplier's files): a crossbar placed between two posts with a connection at
# both ends, changed at both junctions in Connector, the pickers with only
# what fits, also where nothing does (mitcad#8172), and the ends' codes in the
# Cut List.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-connections-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-connections-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-connections.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
make_build_connections_fixture "$cli" "$here/ui-scripts" "$work" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log"; ui_fail 'mitcad-cli: the library and the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-connections.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-connections.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'connections driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Placed with 2 connection(s)' 'a crossbar placed with a connection at both ends'
ui_expect_log ', at 2 junctions, in place of the one there' 'both junctions joined another way at once'
ui_expect_log 'Part picker empty: nothing fits' "None alone on a profile's end, where nothing fits"
ui_expect_log ', codes A M5, B M5' "the cut list has the codes of the crossbar's ends"
ui_expect_log 'TestDriver: done' 'profiles joined while placing, in Connector and in the Cut List'
ui_finish 'UI connections of profiles'
