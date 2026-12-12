# SPDX-License-Identifier: MIT
# The reference edge flange at the Adjacent bend position (mitcad#4378;
# f3d-sheet-adjacent-test.cmake), found by its content id in
# MITCAD_F3D_MODELS: the flange's edge position, every item parametric, the
# Flange verified, the stored body's volume, area and 16 faces, the replay
# matching; skipped without the design.
add_test(NAME cli.f3d_sheet_adjacent
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-adjacent-test.cmake")
set_tests_properties(cli.f3d_sheet_adjacent PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "sheet adjacent: skipped")
