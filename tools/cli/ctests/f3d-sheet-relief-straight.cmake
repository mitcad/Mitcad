# SPDX-License-Identifier: MIT
# The reference edge flange with the rule's straight bend relief at the
# notch's inner corner (mitcad#3877; f3d-sheet-relief-straight-test.cmake),
# found by its content id in MITCAD_F3D_MODELS: every item parametric, the
# Flange verified, the stored body's volume and area and its 18 faces (the
# relief's side one face with the notch's side), the replay matching;
# skipped without the design.
add_test(NAME cli.f3d_sheet_relief_straight
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-relief-straight-test.cmake")
set_tests_properties(cli.f3d_sheet_relief_straight PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "sheet relief straight: skipped")
