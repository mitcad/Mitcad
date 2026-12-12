# SPDX-License-Identifier: MIT
# The reference flange on two edges with a tear corner relief (mitcad#4385;
# f3d-sheet-corner-4385-test.cmake), found by its content id in
# MITCAD_F3D_MODELS: one Flange on both edges with the corner shape
# Diagonal, every item parametric and the stored body matched; skipped
# without the design.
add_test(NAME cli.f3d_sheet_corner_tear
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" -DCASE=tear
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-corner-4385-test.cmake")
set_tests_properties(cli.f3d_sheet_corner_tear PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "sheet corner tear: skipped")
