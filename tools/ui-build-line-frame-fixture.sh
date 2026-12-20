# SPDX-License-Identifier: MIT
# Shared Linux and macOS preparation for the Profile Frame UI test.
make_build_line_frame_fixture() {
  local cli=$1 scripts=$2 work=$3
  local library=$work/test-profiles url
  export MITCAD_LIBRARIES_DIR=$work/cache

  # Quote the local library path for JSON, then for sed's replacement.
  url=${library//\\/\\\\}
  url=${url//\"/\\\"}
  url=$(printf '%s' "$url" | sed 's/[\\&|]/\\&/g') || return 1
  "$cli" library init "$library" --id test-profiles --name "Test profiles" --license MIT &&
    mkdir -p "$library/profiles" &&
    "$cli" run "$scripts/derived-part-edit-profile.json" --save "$library/profiles/p-rows-test.mitcad" &&
    cp "$scripts/derived-part-edit-library.json" "$library/mitcad-library.json" &&
    git -C "$library" add -A &&
    git -C "$library" -c user.name=T -c user.email=t@example.invalid commit -q -m 'Test part' &&
    git -C "$library" tag v1.0.0 &&
    "$cli" library fetch "$library" &&
    sed "s|LIBRARY_URL|$url|g" "$scripts/build-line-frame.json" > "$work/design.json" &&
    "$cli" run "$work/design.json" --save "$work/build-line-frame.mitcad" &&
    # Keep both rows, but fetch a newer library whose default is Large.
    # The frame already saved above uses the first version's default Small.
    sed 's/"default": "Small"/"default": "Large"/' "$scripts/derived-part-edit-profile.json" > "$work/profile-v2.json" &&
    "$cli" run "$work/profile-v2.json" --save "$library/profiles/p-rows-test.mitcad" --force &&
    sed 's/"library_version": "1.0.0"/"library_version": "1.1.0"/' \
      "$scripts/derived-part-edit-library.json" > "$library/mitcad-library.json" &&
    git -C "$library" add -A &&
    git -C "$library" -c user.name=T -c user.email=t@example.invalid commit -q -m 'Make Large the default' &&
    git -C "$library" tag v1.1.0 &&
    "$cli" library fetch "$library"
}
