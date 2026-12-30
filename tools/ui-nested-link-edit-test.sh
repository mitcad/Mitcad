#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp
# check-all sources: core/model/src/document/in_place_chain.rs core/model/src/document/edit_in_place.rs core/model/src/document/link_updates.rs core/model/src/document/link_tree.rs core/model-api/src/edit_in_place.rs core/ffi/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/nested-link-edit.mitcad-ui tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/nested-link-edit-sub.json tools/ui-scripts/nested-link-edit-top.json
# Edit in Place of a part that a linked subassembly links in turn
# (mitcad#7205, GitHub mitcad/Mitcad#1998): from the top assembly the part's
# own file is edited, a sketch in it accepted, Save writes that file, Finish
# shows the edit in the top at once in one undo step, the subassembly's file
# is not written, and Open Linked Design of the part opens the part
# (tools/ui-scripts/nested-link-edit.mitcad-ui).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-nested-link-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/nested-link-edit.mitcad-ui
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" || exit 1
# Each made in the folder of the design it links: the links are part.mitcad
# and sub.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/nested-link-edit-sub.json" --save "$work/sub.mitcad") || exit 1
(cd "$work" && "$cli" run "$here/ui-scripts/nested-link-edit-top.json" --save "$work/top.mitcad") || exit 1
cp "$work/sub.mitcad" "$work/sub-before.txt"
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/top.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'nested link edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'a part inside a linked subassembly: edited in its own file from the top, and opened'
if cmp -s "$work/sub.mitcad" "$work/sub-before.txt"; then
  echo 'ok: the subassembly file is not written'
else
  ui_fail 'the subassembly file was written'
fi
ui_finish 'UI nested link edit'
