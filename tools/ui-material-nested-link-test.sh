#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserMaterialMenu.cpp app/print/MaterialTargets.cpp
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowLinks.cpp app/files/LinkedSource.cpp
# check-all sources: core/model-api/src/material_targets.rs core/model/src/document/linked_looks.rs
# check-all sources: core/model/src/document/in_place_chain.rs tools/cli
# check-all sources: tools/ui-scripts/material-nested-link.mitcad-ui tools/ui-scripts/material-nested-sub.json
# check-all sources: tools/ui-scripts/material-nested-top.json tools/ui-scripts/material-linked-source.json
# Material ▸ of a part that a linked subassembly links in turn from its own
# file (mitcad#7209, follow-up of mitcad#7205), under the top assembly's
# Assembly policy, through the real UI
# (tools/ui-scripts/material-nested-link.mitcad-ui): its Edit in Place edits
# the part's file, not the subassembly's, a material set there shows in the
# top after Finish, and its Open Linked Design opens the part's file. A
# plain linked design's: tools/ui-material-linked-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-material-nested-link-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-material-nested-link.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/material-nested-link.mitcad-ui

# design json file: a design written by mitcad-cli in the designs' folder,
# where the files it links are; its output shown on a failure.
design() {
  (cd "$work" && "$cli" run "$1" --save "$2") > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli could not make $(basename "$2")"; exit 1; }
}
design "$here/ui-scripts/material-linked-source.json" "$work/part.mitcad"
design "$here/ui-scripts/material-nested-sub.json" "$work/sub.mitcad"
design "$here/ui-scripts/material-nested-top.json" "$work/top.mitcad"

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/top.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'nested linked material driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' "the material of a part inside a linked subassembly: edited in the part's file, and that file opened"
ui_finish 'UI nested linked material'
