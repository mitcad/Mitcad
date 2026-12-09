# SPDX-License-Identifier: MIT
# A rounding whose wall closes to zero height onto a corner rounding
# (mitcad#3936; f3d-wall-closing-rounding-test.cmake), the reported design
# found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: every
# item parametric, the replay matching, Fillet5 verified; skipped without
# the design.
add_test(NAME cli.f3d_wall_closing_rounding
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-wall-closing-rounding-test.cmake")
set_tests_properties(cli.f3d_wall_closing_rounding PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d wall closing rounding: skipped")
