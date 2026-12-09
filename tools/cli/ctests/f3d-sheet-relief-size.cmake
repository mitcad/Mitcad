# SPDX-License-Identifier: MIT
# The reference edge flange whose rule has a bend relief of its own size
# (mitcad#3848; f3d-sheet-relief-size-test.cmake), found by its content id
# in MITCAD_F3D_MODELS: the Flange with the rule's relief width and depth,
# every item parametric and the stored body's volume and area matched;
# skipped without the design.
add_test(NAME cli.f3d_sheet_relief_size
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-relief-size-test.cmake")
set_tests_properties(cli.f3d_sheet_relief_size PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "sheet relief size: skipped")
