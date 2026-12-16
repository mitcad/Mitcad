# SPDX-License-Identifier: MIT
# Roundings along channels whose ends pass through slots in thin walls
# (mitcad#4960; f3d-floor-loop-roundings-test.cmake), the design found by
# its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Mirror3 verified
# without the file's body, the replay first deviating at Fillet34, which
# with Fillet44 falls back until the rounding runs on past a channel's end
# (mitcad#5061, after mitcad#5026); skipped without the design.
add_test(NAME cli.f3d_floor_loop_roundings
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-floor-loop-roundings-test.cmake")
set_tests_properties(cli.f3d_floor_loop_roundings PROPERTIES TIMEOUT 1200
  SKIP_REGULAR_EXPRESSION "f3d floor loop roundings: skipped")
