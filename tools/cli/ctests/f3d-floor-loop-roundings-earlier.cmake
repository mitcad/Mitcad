# SPDX-License-Identifier: MIT
# The roundings along channels whose ends pass through slots in thin walls
# on the earlier of the design's two versions alone (mitcad#5057;
# f3d-floor-loop-roundings-test.cmake): cli.f3d_floor_loop_roundings takes
# the first version found, which is the later one when both are there. The
# same expectations: Mirror3 verified, the replay first deviating at
# Fillet34, Fillet34 falling back (its rib-side end is not built, by the
# owner's decision in mitcad#5061) and Fillet44 until mitcad#5061, the seven
# skipped items; skipped without the design.
add_test(NAME cli.f3d_floor_loop_roundings.a9e82a9a
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=a9e82a9a"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-floor-loop-roundings-test.cmake")
set_tests_properties(cli.f3d_floor_loop_roundings.a9e82a9a PROPERTIES TIMEOUT 1200
  SKIP_REGULAR_EXPRESSION "f3d floor loop roundings: skipped")
