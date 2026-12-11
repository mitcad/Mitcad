#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowFiles.cpp app/files/MainWindowOpenSave.cpp
# check-all sources: app/files/MainWindowProjects.cpp app/files/MainWindowVersions.cpp app/MainWindow.cpp app/WindowManager.cpp
# check-all sources: core/vcs core/model/src/document/edit_in_place.rs core/model-api/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-versions.mitcad-ui tools/ui-scripts/edit-in-place-top.json
# check-all sources: tools/ui-scripts/edit-in-place-holder.json tools/ui-scripts/edit-in-place-part.json
# Save targets with a shared source in a project with versions
# (mitcad#4278): the project's versions and files of A (top.mitcad, which
# links B with its components), B (holder.mitcad, which links C) and C
# (part.mitcad, read-only), while B is edited in place from A with pending
# edits (driven by tools/ui-scripts/edit-in-place-versions.mitcad-ui):
#   1. Finish, then Continue Editing: no file written, no version.
#   2. Save As (refused in words, no place offered), Save with Description
#      canceled, and Close, then Continue Editing: no file written, no
#      version, the edits still pending.
#   3. Save with Description in the mode: a version of B with its
#      description, none of A or C; A's Save after Finish: a version of A
#      only.
#   4. Finish, then Save Source: a version of B only; A's Save: A only.
#   5. A newer version of B saved elsewhere while B has pending edits: the
#      source's save is refused, B's file and versions are the newer
#      ones, the edits stay pending.
#   6. Close, then Discard: the edits dropped, nothing written.
# C is never written and gets no version. A local project (no remote, so
# no edit locks: their routes are tools/ui-edit-in-place-project-test.sh);
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-edit-in-place-versions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-edit-in-place-versions.XXXXXX")
trap 'chmod -R u+w -- "${work:?}" 2> /dev/null; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/edit-in-place-versions.mitcad-ui

# The driver's step that waits for the test's file `name`: it has done
# everything before it (the driver logs each step as it starts it).
reached() {
  local _
  for _ in $(seq 1 $(($2 * 10))); do
    grep -aqE "^TestDriver: line [0-9]+: expect-file .*/$1'" "$UI_LOG" && { echo "ok   the driver waits for $1"; return 0; }
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  ui_fail "the driver did not reach the step that waits for $1 within $2 s"
}

# The project: C, B made in C's folder (its link is part.mitcad), and A
# made in B's (its link is holder.mitcad), in one first version each.
proj=$work/shop
"$cli" project init "$proj" --author "Ada Tester <ada@example.invalid>" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli project init"; }
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$proj/part.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "the part"; }
(cd "$proj" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$proj/holder.mitcad") \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "the holder"; }
(cd "$proj" && "$cli" run "$here/ui-scripts/edit-in-place-top.json" --save "$proj/top.mitcad") \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "the top assembly"; }
git -C "$proj" add -A
git -C "$proj" commit -qm "Add the top assembly, the holder and the part" || ui_fail "the first versions"
# Read access only to C.
chmod a-w "$proj/part.mitcad" || ui_fail "chmod of part.mitcad"
for name in top holder part; do
  cp "$proj/$name.mitcad" "$work/$name-original.mitcad"
done

# versions name: the number of versions of name.mitcad.
versions() { git -C "$proj" log --format=%H -- "$1.mitcad" | wc -l | tr -d ' '; }

# expect_versions a b c: the versions of A, B and C.
expect_versions() {
  local found
  found="$(versions top) $(versions holder) $(versions part)"
  [ "$found" = "$1 $2 $3" ] || ui_fail "versions of top, holder and part: $found, not $1 $2 $3"
  echo "ok   versions of top, holder and part: $found"
}

# same name copy: name.mitcad is as `copy` was kept.
same() {
  cmp -s "$proj/$1.mitcad" "$work/$2" || ui_fail "$1.mitcad is not as $2"
  echo "ok   $1.mitcad as $2"
}

# C as it was made, still read-only, never versioned again.
part_kept() {
  same part part-original.mitcad
  [ -w "$proj/part.mitcad" ] && [ "$(id -u)" != 0 ] && ui_fail "part.mitcad is writable again"
  return 0
}

expect_versions 1 1 1

ui_start_display
ui_start_app --ui=qt --no-mcp --open "$proj/top.mitcad"

echo "--- 1. Finish, then Continue Editing: nothing written"
reached continued 240
expect_versions 1 1 1
same top top-original.mitcad
same holder holder-original.mitcad
part_kept
: > "$work/continued"

echo "--- 2. Save As, Save with Description canceled, Close, then Continue Editing: nothing written"
reached canceled 240
expect_versions 1 1 1
same top top-original.mitcad
same holder holder-original.mitcad
part_kept
: > "$work/canceled"

echo "--- 3. Save with Description in the mode: a version of the holder; the top's Save: a version of the top"
reached described 240
expect_versions 1 2 1
[ "$(git -C "$proj" log -1 --format=%s -- holder.mitcad)" = "Fourth box saved in place" ] ||
  ui_fail "the holder's version does not have its description"
same top top-original.mitcad
part_kept
cp "$proj/holder.mitcad" "$work/holder-described.mitcad"
: > "$work/described"
reached holder-saved 240
expect_versions 2 2 1
same holder holder-described.mitcad
part_kept
: > "$work/holder-saved"

echo "--- 4. Finish, then Save Source: a version of the holder; the top's Save: a version of the top"
reached sourced 240
expect_versions 3 3 1
cmp -s "$proj/holder.mitcad" "$work/holder-described.mitcad" && ui_fail "Save Source did not write holder.mitcad"
part_kept
cp "$proj/holder.mitcad" "$work/holder-sourced.mitcad"
: > "$work/sourced"

echo "--- 5. A newer version of the holder saved elsewhere: the source's save refused, the edits kept"
reached newer-saved 240
(cd "$proj" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$proj/holder.mitcad") \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "the newer holder"; }
git -C "$proj" commit -qm "The holder saved elsewhere" -- holder.mitcad || ui_fail "the newer holder's version"
cp "$proj/holder.mitcad" "$work/holder-newer.mitcad"
expect_versions 3 4 1
: > "$work/newer-saved"
reached refused 240
expect_versions 3 4 1
same holder holder-newer.mitcad
part_kept
: > "$work/refused"

echo "--- 6. Close, then Discard: nothing written"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || ui_fail "MitCad ended with an error"
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' 'Continue Editing, Save As, Close, Save with Description, Save Source, a newer source and Discard'
expect_versions 3 4 1
same holder holder-newer.mitcad
part_kept
ui_finish 'UI Edit in Place save targets and versions'
