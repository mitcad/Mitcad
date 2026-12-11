# SPDX-License-Identifier: MIT
# The reference revolve with two side angles (mitcad#3975;
# f3d-rev-two-sides-test.cmake), found by its content id in
# MITCAD_F3D_MODELS: both items parametric with their inputs read, the
# revolve turned the file's way; skipped without the design.
add_test(NAME cli.f3d_rev_two_sides
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rev-two-sides-test.cmake")
set_tests_properties(cli.f3d_rev_two_sides PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "revolve two sides: skipped")
