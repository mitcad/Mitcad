# SPDX-License-Identifier: MIT
# What the woodworking UI tests share (mitcad#2604, mitcad#3737): the
# designs their input scripts (tools/ui-scripts/<name>.mitcad-ui) run on,
# made with mitcad-cli, for the Linux runners (tools/ui-<name>-test.sh,
# through wood_ui_test) and the macOS one (tools/ui-macos-wood-test.sh);
# tools/ui-windows-wood-test.ps1 makes the same designs on Windows. Sourced.
#
#   wood_fixture NAME DIR CLI
#       makes the design of the script NAME in DIR with the mitcad-cli CLI:
#       WOOD_ARGS (an array) the app's arguments for it (`--open
#       DIR/NAME.mitcad`, or `--demo`), WOOD_STEP_MS the script's pause
#       between steps (empty: the driver's default tick); exports what the script needs besides
#       (MITCAD_LIBRARIES_DIR with the test's own hardware library,
#       MITCAD_CAM_LIBRARY_DIR, MITCAD_PRINT_LIBRARY_DIR). The tools'
#       output goes to DIR/fixture.log; non-zero when one of them failed.
#   wood_ui_test NAME DESCRIPTION
#       (Linux, after tools/ui-test-lib.sh) the design made in a work folder
#       of its own (in TMPDIR, without one in build/), the app run with the
#       script on the hidden display until the script ends, its
#       `TestDriver: done` expected.
#
# The designs (each script's header says what it does on it):
#   casework, casework-hardware   an empty design (ui-scripts/casework.json);
#                                 casework-hardware with a library of a
#                                 synthetic cup hinge and drawer slide
#                                 (ui-scripts/casework-hardware-hinge.json,
#                                 ui-scripts/casework-hardware-slide.json),
#                                 fetched from a local git repository
#   wood-joint, wood-joint-members, cam-router-edge, cam-v-carve
#                                 ui-scripts/<name>.json
#   wood-joint-panels, panel-grain-banding, wood-shop-drawings
#                                 ui-scripts/<name>.json run on the synthetic
#                                 board and sheet of tools/cli/tests/build_panels.mitcad
#   timber-cut-list               ui-scripts/timber-cut-list.json run on the
#                                 synthetic timber and profile of
#                                 tools/cli/tests/build_timber_stock.mitcad
#   build-replace-profile         ui-scripts/build-replace-profile.json run on
#                                 the synthetic slot profiles of
#                                 tools/cli/tests/build_part_swap.mitcad, with
#                                 a library of a wider one
#                                 (ui-scripts/build-replace-profile-part.json,
#                                 build-replace-profile-library.json), fetched
#                                 from a local git repository
#   router-edge                   the demo block (--demo)

WOOD_TOOLS=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

# wood_run DIR CLI ARGS...: mitcad-cli, its output added to DIR/fixture.log.
wood_run() {
  local dir=$1 cli=$2
  shift 2
  "$cli" "$@" >> "$dir/fixture.log" 2>&1
}

# wood_hardware_library DIR CLI: the library test-cabinet-hardware with a
# cup hinge (its mount frame `door`) and a drawer slide (`side`), tagged
# and fetched into DIR/cache (MITCAD_LIBRARIES_DIR).
wood_hardware_library() {
  local dir=$1 cli=$2 lib=$1/test-cabinet-hardware
  export MITCAD_LIBRARIES_DIR=$dir/cache
  wood_run "$dir" "$cli" library init "$lib" --id test-cabinet-hardware --name "Test cabinet hardware" \
    --license MIT || return 1
  wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/casework-hardware-hinge.json" \
    --save "$dir/cup-hinge-test.mitcad" || return 1
  wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/casework-hardware-slide.json" \
    --save "$dir/drawer-slide-test.mitcad" || return 1
  wood_run "$dir" "$cli" library add "$lib" "$dir/cup-hinge-test.mitcad" --id cup-hinge-test \
    --name "Cup hinge test" --designation "Cup hinge test" --category hardware || return 1
  wood_run "$dir" "$cli" library add "$lib" "$dir/drawer-slide-test.mitcad" --id drawer-slide-test \
    --name "Drawer slide test" --designation "Drawer slide test" --category hardware || return 1
  local g=(git -C "$lib" -c user.name=T -c user.email=t@example.invalid)
  "${g[@]}" add -A >> "$dir/fixture.log" 2>&1 || return 1
  "${g[@]}" commit -q -m 'Test parts' >> "$dir/fixture.log" 2>&1 || return 1
  "${g[@]}" tag v1.0.0 >> "$dir/fixture.log" 2>&1 || return 1
  wood_run "$dir" "$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR"
}

# wood_profile_library DIR CLI: the library test-slot-profiles with a 40 mm
# slot profile, tagged and fetched into DIR/cache (MITCAD_LIBRARIES_DIR).
wood_profile_library() {
  local dir=$1 cli=$2 lib=$1/test-slot-profiles
  export MITCAD_LIBRARIES_DIR=$dir/cache
  mkdir -p "$lib"
  wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/build-replace-profile-part.json" \
    --save "$lib/slot40.mitcad" || return 1
  cp "$WOOD_TOOLS/ui-scripts/build-replace-profile-library.json" "$lib/mitcad-library.json" || return 1
  printf 'MIT\n' > "$lib/LICENSE"
  local g=(git -C "$lib" -c user.name=T -c user.email=t@example.invalid)
  "${g[@]}" init -q >> "$dir/fixture.log" 2>&1 || return 1
  "${g[@]}" add -A >> "$dir/fixture.log" 2>&1 || return 1
  "${g[@]}" commit -q -m 'Test profile' >> "$dir/fixture.log" 2>&1 || return 1
  "${g[@]}" tag v1.0.0 >> "$dir/fixture.log" 2>&1 || return 1
  wood_run "$dir" "$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR"
}

wood_fixture() {
  local name=$1 dir=$2 cli=$3 design=$2/$1.mitcad
  mkdir -p "$dir"
  : > "$dir/fixture.log"
  WOOD_ARGS=(--open "$design")
  # Empty: the test driver's default tick (mitcad#5993).
  WOOD_STEP_MS=
  case $name in
    router-edge)
      WOOD_ARGS=(--demo)
      ;;
    casework)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/casework.json" --save "$design" || return 1
      ;;
    casework-hardware)
      wood_hardware_library "$dir" "$cli" || return 1
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/casework.json" --save "$design" || return 1
      ;;
    wood-joint)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/wood-joint.json" --save "$design" || return 1
      ;;
    wood-joint-members)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/wood-joint-members.json" --save "$design" || return 1
      ;;
    cam-router-edge)
      export MITCAD_CAM_LIBRARY_DIR=$dir/cam-library
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/cam-router-edge.json" --save "$design" || return 1
      ;;
    wood-joint-panels)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/wood-joint-panels.json" \
        --open "$WOOD_TOOLS/cli/tests/build_panels.mitcad" --save "$design" || return 1
      ;;
    panel-grain-banding)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/panel-grain-banding.json" \
        --open "$WOOD_TOOLS/cli/tests/build_panels.mitcad" --save "$design" || return 1
      ;;
    wood-shop-drawings)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/wood-shop-drawings.json" \
        --open "$WOOD_TOOLS/cli/tests/build_panels.mitcad" --save "$design" || return 1
      ;;
    # The cut list of timber from two ranges of stock lengths (mitcad#7302).
    timber-cut-list)
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/timber-cut-list.json" \
        --open "$WOOD_TOOLS/cli/tests/build_timber_stock.mitcad" --save "$design" || return 1
      ;;
    # A placed profile replaced by a library's (mitcad#7465).
    build-replace-profile)
      wood_profile_library "$dir" "$cli" || return 1
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/build-replace-profile.json" \
        --open "$WOOD_TOOLS/cli/tests/build_part_swap.mitcad" --save "$design" || return 1
      ;;
    # V-Carve's text and whole sketches (mitcad#5836).
    cam-v-carve)
      export MITCAD_CAM_LIBRARY_DIR=$dir/cam-library
      # The font folder its typed text's font is chosen from (mitcad#6177).
      mkdir -p "$dir/fonts"
      cp "$WOOD_TOOLS/../core/model/data/fonts/LiberationSans-Regular.ttf" "$dir/fonts/" || return 1
      wood_run "$dir" "$cli" run "$WOOD_TOOLS/ui-scripts/cam-v-carve.json" --save "$design" || return 1
      ;;
    *)
      echo "no woodworking UI test design named $name" >> "$dir/fixture.log"
      return 1
      ;;
  esac
}

wood_ui_test() {
  local name=$1 description=$2 root cli
  root=$(cd "$WOOD_TOOLS/.." && pwd)
  cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
  mkdir -p "$root/build"
  WOOD_WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-$name.XXXXXX") || exit 2
  trap 'ui_cleanup; rm -rf -- "${WOOD_WORK:?}"' EXIT
  wood_fixture "$name" "$WOOD_WORK" "$cli" || { cat "$WOOD_WORK/fixture.log"; ui_fail "mitcad-cli: the design"; exit 1; }
  export MITCAD_TEST_WORK=$WOOD_WORK MITCAD_TEST_STEP_MS=$WOOD_STEP_MS
  export MITCAD_TEST_INPUT=$WOOD_TOOLS/ui-scripts/$name.mitcad-ui
  ui_start_display
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "${WOOD_ARGS[@]}"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the $name driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the $name driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$description"
  # Only the app's own line counts: the driver's trace of the scripts'
  # expect-never 'Recompute failed|…' step carries the same words.
  grep -Eq '^Recompute failed' "$UI_LOG" && ui_fail "a recompute failed"
  ui_finish "UI $name test"
}
