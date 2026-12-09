# SPDX-License-Identifier: MIT
# The reference flange on two edges with a trim to bend corner relief
# (mitcad#3820; f3d-sheet-corner-trim-test.cmake), found by its content id
# in MITCAD_F3D_MODELS: one mitred Flange on both edges with the corner
# shape Trim to Bend, every item parametric and the stored body matched;
# skipped without the design.
add_test(NAME cli.f3d_sheet_corner_trim
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-corner-trim-test.cmake")
set_tests_properties(cli.f3d_sheet_corner_trim PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "sheet corner trim: skipped")
