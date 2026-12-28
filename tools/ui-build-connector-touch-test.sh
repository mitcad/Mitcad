#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/FastenerClashes.cpp app/build/FastenerClashes.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/NoticePlaces.cpp
# check-all sources: app/framework/MessageBand.cpp app/MainWindow.cpp app/MainWindowNoticeHover.cpp
# check-all sources: core/model-build/src/clearance.rs core/model-build/src/connect.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-connector-touch.mitcad-ui tools/ui-scripts/build-connector-touch-open.mitcad-ui
# check-all sources: tools/ui-scripts/build-connector-touch.json tools/ui-scripts/build-connector-touch-library.json
# check-all sources: tools/ui-scripts/build-connector-touch-profile.json tools/ui-scripts/build-connector-touch-bracket.json
# check-all sources: tools/ui-scripts/build-connector-touch-screw.json tools/ui-scripts/build-connector-touch-nut.json
# The warning about a connector's screws whose heads touch (mitcad#6316,
# mitcad#3655) through the real UI, with a library of a synthetic 20 x 20
# BUILD profile and a bracket with round holes, its nut and its screw, made
# here (mitcad-cli; no supplier's files), fetched from a local git
# repository, and a design of two of the profiles meeting in an L
# (tools/ui-scripts/build-connector-touch.mitcad-ui): the Connector panel
# warns, and so does the message band after Connect, after Flip and after
# Fasteners puts them into the bracket again; the pointer over each warning
# paints its places. Then a design whose bracket was placed while its library listed
# no holes, listed since: opening it puts the fasteners into the holes and
# the band says that they touch
# (tools/ui-scripts/build-connector-touch-open.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-connector-touch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-connector-touch.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
made() { # made LOG WHAT COMMAND...: mitcad-cli, its output shown when it fails
  local log=$work/$1.log what=$2
  shift 2
  "$cli" "$@" > "$log" 2>&1 || { cat "$log"; ui_fail "mitcad-cli: $what"; }
}

# The parts' designs, once for both libraries.
for part in profile bracket screw nut; do
  made "$part" "the $part" run "$here/ui-scripts/build-connector-touch-$part.json" --save "$work/$part.mitcad"
done
# library DIR MANIFEST: a library of the parts with that manifest, tagged and
# fetched into MITCAD_LIBRARIES_DIR.
library() {
  made library-init 'library init' library init "$1" --id test-profiles --name "Test profiles" --license MIT
  mkdir -p "$1/profiles" "$1/connectors" "$1/fasteners"
  cp "$work/profile.mitcad" "$1/profiles/p-touch-test.mitcad"
  cp "$work/bracket.mitcad" "$1/connectors/touch-bracket-test.mitcad"
  cp "$work/screw.mitcad" "$1/fasteners/touch-screw-test.mitcad"
  cp "$work/nut.mitcad" "$1/fasteners/touch-nut-test.mitcad"
  cp "$2" "$1/mitcad-library.json"
  g "$1" add -A
  g "$1" commit -q -m 'Test parts'
  g "$1" tag v1.0.0
  made library-fetch 'library fetch' library fetch "$1"
}

# The design whose bracket was placed while its fasteners listed no hole
# frames, so that they are on its face frames, clear of each other; its
# source then lists the holes, as after an update of the library part.
export MITCAD_LIBRARIES_DIR=$work/cache-unlisted
mkdir -p "$work/unlisted"
python3 -I - "$here/ui-scripts/build-connector-touch-library.json" "$work/unlisted.json" << 'EOF' || ui_fail 'the manifest without holes'
import json, sys
manifest = json.load(open(sys.argv[1], encoding="utf-8"))
for part in manifest["components"]:
    for fastener in part["build"].get("connector", {}).get("fasteners", []):
        del fastener["frames"]
json.dump(manifest, open(sys.argv[2], "w", encoding="utf-8"))
EOF
library "$work/unlisted/test-profiles" "$work/unlisted.json"
python3 -I - "$here/ui-scripts/build-connector-touch.json" "$work/unlisted/test-profiles" "$work/unlisted-design.json" << 'EOF' || ui_fail 'the script of the design to upgrade'
import json, sys
steps = json.loads(open(sys.argv[1], encoding="utf-8").read().replace("LIBRARY_URL", sys.argv[2]))
steps.append({"cmd": "build_connect", "junction": "C2:end_b|C1:end_a",
              "part": {"library": "test-profiles", "url": sys.argv[2], "rev": "HEAD", "component": "touch-bracket-test"}})
steps.append({"expect": {"query": {"query": "build_clashes"}, "result": {"clashes": []}}})
json.dump(steps, open(sys.argv[3], "w", encoding="utf-8"))
EOF
made unlisted-design 'the design to upgrade' run "$work/unlisted-design.json" --save "$work/unlisted.mitcad"
python3 -I - "$work/unlisted.mitcad" "$work/upgrade.mitcad" << 'EOF' || ui_fail 'the holes listed in the design to upgrade'
import json, sys
design = json.load(open(sys.argv[1], encoding="utf-8"))
listed = 0
for source in design["library_sources"]:
    for fastener in ((source.get("build") or {}).get("connector") or {}).get("fasteners", []):
        fastener["frames"] = [fastener["frame"] + "_hole_1"]
        listed += 1
assert listed == 2, listed
json.dump(design, open(sys.argv[2], "w", encoding="utf-8"))
EOF

# The library with the holes listed, and the design of the two profiles.
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-profiles
library "$lib" "$here/ui-scripts/build-connector-touch-library.json"
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-connector-touch.json" > "$work/design.json"
made design 'the design' run "$work/design.json" --save "$work/build-connector-touch.mitcad"

export MITCAD_TEST_WORK=$work
ui_start_display
# driven SCRIPT DESIGN: the app run through an input script on a design.
driven() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

echo "--- 1. Connector, Connect, Flip and Fasteners"
driven build-connector-touch.mitcad-ui "$work/build-connector-touch.mitcad"
ui_expect_log 'Notice hover highlighted: panel: box ' "the panel's warning paints the two heads"
ui_expect_log 'Notice hover highlighted: message band: occurrence ' "the band's warning paints the two screws"
ui_expect_log 'TestDriver: done' 'the heads that touch: in the panel, after Connect, Flip and Fasteners'

echo "--- 2. Opening a design whose fasteners the upgrade puts into the holes"
driven build-connector-touch-open.mitcad-ui "$work/upgrade.mitcad"
count=$(grep -c '^Status warning: The screw heads of the connector touch each other' "$UI_LOG")
[ "$count" = 1 ] || ui_fail "opening says $count times that the heads touch, not once"
echo 'ok   opening says once that the heads touch'
ui_expect_log 'TestDriver: done' "opening paints the two screws under the pointer"
ui_finish 'UI fasteners that touch'
