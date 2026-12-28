# SPDX-License-Identifier: MIT
# The test library of Piping and the design that uses it (mitcad#7161), for
# the tests that source this (tools/ui-build-piping-test.sh,
# tools/ui-macos-build-piping-test.sh, tools/ui-build-piping-look.sh).

# piping_design <mitcad-cli> <tools/ui-scripts> <folder>: the library of
# <ui-scripts>/piping in <folder>/test-piping, tagged v1.0.0, its licence that
# of a library for subscribers, and <folder>/build-piping.mitcad, made with a
# library cache of its own (<folder>/cli-cache).
piping_design() {
  local cli=$1 scripts=$2 work=$3 lib=$3/test-piping steps name pid
  local pids=()
  mkdir -p "$lib/parts" || return 1
  for steps in "$scripts"/piping/*.json; do
    name=$(basename "$steps" .json)
    [ "$name" = mitcad-library ] && continue
    "$cli" run "$steps" --save "$lib/parts/$name.mitcad" &
    pids+=($!)
    # Four at a time.
    if [ "${#pids[@]}" -ge 4 ]; then
      wait "${pids[0]}" || return 1
      pids=("${pids[@]:1}")
    fi
  done
  for pid in "${pids[@]}"; do
    wait "$pid" || return 1
  done
  sed 's/"license": "MIT"/"license": "LicenseRef-MitCad-Part-Library-1.0"/' \
    "$scripts/piping/mitcad-library.json" > "$lib/mitcad-library.json" || return 1
  "$cli" library index "$lib" || return 1
  git -C "$lib" init -q || return 1
  git -C "$lib" add -A || return 1
  git -C "$lib" -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test piping' || return 1
  git -C "$lib" tag v1.0.0 || return 1
  MITCAD_LIBRARIES_DIR=$work/cli-cache "$cli" library fetch "$lib" || return 1
  MITCAD_LIBRARIES_DIR=$work/cli-cache "$cli" run "$scripts/build-piping.json" --save "$work/build-piping.mitcad"
}
