#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DisplayMeshes.cpp app/framework/DisplayMeshes.hpp app/framework/DocumentSession.cpp
# check-all sources: app/framework/CommandSession.cpp app/view/ViewTessellation.hpp app/commands/SweepCommands.cpp
# check-all sources: app/translations/mitcad_fr.ts tools/ui-scripts/helix-side-reported.mitcad-ui
# check-all sources: tools/ui-scripts/helix-side-reopened.mitcad-ui tools/cli
# The side of a solid Helix of more than one turn on the reported design of
# MitCad Cloud report #2714 (mitcad#7825), when the private test files have
# it (MITCAD_MITCAD_REPORTED, cloud-2714/; never committed; the archive and
# its design found by their content ids, the test skipped without them), in
# French (fr_CA), as reported. A slow preview gave the side up, and OK kept
# the body without it: outlines only. tools/ui-scripts/
# helix-side-reported.mitcad-ui takes Helix1 from one turn to three with
# such a preview, and to 2.5 with OK pressed at once;
# helix-side-reopened.mitcad-ui then opens the saved design in a new start.
# Expected: the side drawn and picked each time, the labels Pas in Helix and
# Pente for a roof's slope. The Docked pass opens the reported design itself.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-helix-side-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2714/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = f987e9c8 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2714)"
  exit 77
fi

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-helix-side-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 0e3d5b19 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design 0e3d5b19'
cp -- "$design" "$work/three-turns.mitcad"

export MITCAD_TEST_WORK=$work
export MITCAD_HANG_WATCHDOG_MS=15000
ui_start_display

# helix NAME SCRIPT DESIGN [app arguments]: the script's steps on the design.
helix() {
  local name=$1 script=$2 file=$3
  shift 3
  echo "=== The helix's side, $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --language=fr_CA "$@" --open "$file"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the helix driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the helix driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the side drawn and picked, Pas in Helix"
}

# Not in the Docked twin, whose pass uses nothing this one leaves.
if ui_layout_pass floating; then
  echo '[{"cmd": "set_parameter", "name": "d4", "expression": "1"}]' > "$work/one-turn.json"
  "$cli" run "$work/one-turn.json" --open "$work/three-turns.mitcad" --save "$work/one-turn.mitcad" ||
    ui_fail 'mitcad-cli: Helix1 at one turn'
  helix "one turn to three" helix-side-reported "$work/one-turn.mitcad" --chrome=floating
  helix "opened again" helix-side-reopened "$work/one-turn.mitcad" --chrome=floating
fi
if ui_layout_part docked; then
  helix "Docked" helix-side-reopened "$work/three-turns.mitcad" --chrome=docked
fi
ui_finish "UI side of a reported helix of several turns"
