# SPDX-License-Identifier: MIT
# Shared Linux and macOS preparation for the connections UI test
# (mitcad#7472): the library of a synthetic profile, a screw, a plate and
# two connections, fetched from a local git repository, and the design of
# two of the profiles standing, <work>/build-connections.mitcad; with a
# fourth argument, the design <name>.json of the scripts' folder instead,
# <work>/<name>.mitcad (Delete's tests, mitcad#7845).
make_build_connections_fixture() {
  local cli=$1 scripts=$2 work=$3 design=${4:-build-connections}
  local library=$work/test-profiles url
  export MITCAD_LIBRARIES_DIR=$work/cache

  # Quote the local library path for JSON, then for sed's replacement.
  url=${library//\\/\\\\}
  url=${url//\"/\\\"}
  url=$(printf '%s' "$url" | sed 's/[\\&|]/\\&/g') || return 1
  "$cli" library init "$library" --id test-profiles --name "Test profiles" --license MIT &&
    mkdir -p "$library/profiles" "$library/connectors" "$library/fasteners" &&
    "$cli" run "$scripts/build-connections-profile.json" --save "$library/profiles/p-cored-test.mitcad" &&
    "$cli" run "$scripts/build-connections-screw.json" --save "$library/fasteners/screw-test.mitcad" &&
    "$cli" run "$scripts/build-connections-plate.json" --save "$library/connectors/plate-test.mitcad" &&
    cp "$scripts/build-connections-library.json" "$library/mitcad-library.json" &&
    git -C "$library" add -A &&
    git -C "$library" -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test parts' &&
    git -C "$library" tag v1.0.0 &&
    "$cli" library fetch "$library" &&
    sed "s|LIBRARY_URL|$url|g" "$scripts/$design.json" > "$work/design.json" &&
    "$cli" run "$work/design.json" --save "$work/$design.mitcad"
}
