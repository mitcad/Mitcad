#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowFiles.cpp app/files/MainWindowProjects.cpp app/MainWindow.cpp app/WindowManager.cpp
# check-all sources: tools/ui-scripts/edit-in-place-kept.mitcad-ui tools/ui-scripts/edit-in-place-part.json
# check-all sources: tools/ui-scripts/edit-in-place-part-newer.json tools/ui-scripts/edit-in-place-holder.json tools/cli
# Check that Finish resolves source edits and that holder Save does not
# write the source (mitcad#2781). Then revoke source write access and
# replace its file during Edit in Place. The source saves must be refused.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edit-in-place-kept-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-edit-in-place-kept.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/edit-in-place-kept.mitcad-ui

# wait_for pattern seconds: the line in the application's log.
wait_for() {
  local _
  for _ in $(seq 1 $(($2 * 10))); do
    grep -aqE "$1" "$UI_LOG" && { echo "ok   $1"; return 0; }
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  cat "$UI_LOG" >&2
  ui_fail "'$1' is not in the log after $2 s"
  exit 1
}

# wait_count pattern count seconds: as wait_for, at least `count` times.
wait_count() {
  local _
  for _ in $(seq 1 $(($3 * 10))); do
    [ "$(grep -acE "$1" "$UI_LOG")" -ge "$2" ] && { echo "ok   $1 ($2 times)"; return 0; }
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  cat "$UI_LOG" >&2
  ui_fail "'$1' is not $2 times in the log after $3 s"
  exit 1
}

"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" || exit 1
# The holder made in the part's folder: the link is part.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$work/holder.mitcad") || exit 1
# The part as another program will have written it (two cubes, 2000 mm3).
"$cli" run "$here/ui-scripts/edit-in-place-part-newer.json" --save "$work/newer.mitcad" || exit 1

cp "$work/part.mitcad" "$work/original.mitcad" || exit 1

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"

echo "--- 1. The holder saves without writing the source"
wait_for '^Saved .*/holder[.]mitcad$' 180
cmp -s "$work/part.mitcad" "$work/original.mitcad" || {
  ui_fail "the holder's Save wrote the source"
  exit 1
}
: > "$work/holder-verified"

echo "--- 2. The source loses write access while open"
wait_count '^Edit in Place C[0-9]+: part[.]mitcad read,' 2 180
chmod a-w "$work/part.mitcad" || exit 1
: > "$work/source-readonly"
wait_for 'Write access to part[.]mitcad is required to save the shared source' 120
cmp -s "$work/part.mitcad" "$work/original.mitcad" || {
  ui_fail "the source was written after write access was revoked"
  exit 1
}

echo "--- 3. The source changes on disk while open"
cp "$work/newer.mitcad" "$work/part.tmp" && mv -f "$work/part.tmp" "$work/part.mitcad" || exit 1
: > "$work/part-changed"

for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'edit in place kept driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'Finish resolved source edits and both refused saves preserved them'
if cmp -s "$work/part.mitcad" "$work/newer.mitcad"; then
  echo "ok   part.mitcad keeps the external write after Discard"
else
  ui_fail "the source save overwrote the newer file"
fi
ui_finish 'UI Edit in Place kept edits'
