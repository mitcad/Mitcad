# SPDX-License-Identifier: MIT
# The reference edge flange with the rule's tear bend relief at the notch's
# inner corner (mitcad#4446; f3d-sheet-relief-tear-test.cmake), found by its
# content id in MITCAD_F3D_MODELS: the tear a Tear bend relief, every item
# parametric, the Flange verified, the stored body's volume and its 20
# faces, the replay matching; skipped without the design.
add_test(NAME cli.f3d_sheet_relief_tear
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-relief-tear-test.cmake")
set_tests_properties(cli.f3d_sheet_relief_tear PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "sheet relief tear: skipped")
