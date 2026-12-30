# SPDX-License-Identifier: MIT
# Shared preparation of the UI tests of joints along sketch lines
# (ui-build-joints and ui-build-line-join): a library of one synthetic BUILD
# profile, 20 mm square, fetched from a local git repository, and the design
# of tools/ui-scripts/build-joints.json, a sketch of a rectangle and a line
# across it.
# make_build_joints_fixture CLI SCRIPTS WORK: writes WORK/build-joints.mitcad.
make_build_joints_fixture() {
  local cli=$1 scripts=$2 work=$3
  local library=$work/test-profiles
  export MITCAD_LIBRARIES_DIR=$work/cache
  "$cli" library init "$library" --id test-profiles --name "Test profiles" --license MIT &&
    mkdir -p "$library/profiles" &&
    "$cli" run "$scripts/build-end-meets-profile.json" --save "$library/profiles/p-slot-test.mitcad" &&
    cp "$scripts/build-end-meets-library.json" "$library/mitcad-library.json" &&
    git -C "$library" add -A &&
    git -C "$library" -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test part' &&
    git -C "$library" tag v1.0.0 &&
    "$cli" library fetch "$library" &&
    sed "s|LIBRARY_URL|$library|g" "$scripts/build-joints.json" > "$work/design.json" &&
    "$cli" run "$work/design.json" --save "$work/build-joints.mitcad"
}
