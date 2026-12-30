#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: geometry/src/boolean.cpp app/MainWindowStart.cpp app/files/MainWindowOpenSave.cpp
# A design whose Join ended MitCad while it opened (mitcad#7741), opened as
# its reporter did: by its card on the Start page, then three copies of it by
# File > Open in the same window, with the C library's heap checks on (a
# damaged heap otherwise goes unnoticed in most runs). The design is that of
# MitCad Cloud report 2675 (MITCAD_MITCAD_REPORTED, cloud-2675/; never
# committed), found by its content id; without it the test exits 77, skipped.
# What the opened design holds is cli.revolve_join_swept_ring_reported's to
# check.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-open-swept-ring-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

reported=${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2675
design=""
for candidate in "$reported"/*.mitcad; do
  [ -f "$candidate" ] && [ "$(sha256sum "$candidate" | cut -c1-8)" = ba79dc79 ] && { design=$candidate; break; }
done
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2675)"
  exit 77
fi

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-open-swept-ring.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_PROJECTS_DIR=$work/projects
bracket=$MITCAD_PROJECTS_DIR/Bracket
mkdir -p "$MITCAD_PROJECTS_DIR" "$work/copy"
# (A project with versions: the Start page lists no others.)
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
"$cli" project init "$bracket" --author "$author" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; ui_fail "mitcad-cli project init"; exit 1; }
cp -f "$design" "$bracket/bracket.mitcad"
"$cli" version save "$bracket/bracket.mitcad" -m "Add the design" --author "$author" >> "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; ui_fail "mitcad-cli version save"; exit 1; }
for n in 1 2 3; do cp -f "$design" "$work/copy/copy$n.mitcad"; done
mkdir -p "$UI_CONFIG/Mitcad"
printf '[start]\nbrowseRow=project\nbrowseRoot=%s\n' "$bracket" >> "$UI_CONFIG/Mitcad/Mitcad.conf"

ui_start_display
export MITCAD_START_PAGE=1
# glibc's own: freed memory overwritten, every block through its checked lists.
export MALLOC_PERTURB_=165 GLIBC_TUNABLES=glibc.malloc.tcache_count=0
ui_start_app --no-native-dialogs

echo "--- The design's card on the Start page"
UI_MARK=0 # a new log
ui_expect_new "Start page card Bracket/bracket.mitcad at " "the design's card" 20
ui_mark
ui_step "choose the design"              ui_click_logged "Start page card Bracket/bracket.mitcad"
ui_expect_new "Opened $bracket/bracket.mitcad" "opened from the Start page" 60
ui_focus_main

for n in 1 2 3; do
  echo "--- File > Open of copy $n"
  ui_mark
  ui_step "open (Ctrl+O)"                ui_key ctrl+o
  ui_type_path "Open" "$work/copy/copy$n.mitcad"
  ui_expect_new "Opened $work/copy/copy$n.mitcad" "copy $n opened by File > Open" 60
  ui_focus_main
done
ui_sync
ui_finish "UI open of the reported design with a ball joined into a swept ring"
