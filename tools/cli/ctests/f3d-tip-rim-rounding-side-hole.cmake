# SPDX-License-Identifier: MIT
# A turned part's side hole cut after the axial hole's rim at its tip is
# rounded (mitcad#4026; f3d-tip-rim-rounding-side-hole-test.cmake), the
# design found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS:
# every item parametric with its inputs read, the side hole, its rounding
# and their circular pattern as rolled-back features; skipped without the
# design.
add_test(NAME cli.f3d_tip_rim_rounding_side_hole
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-tip-rim-rounding-side-hole-test.cmake")
set_tests_properties(cli.f3d_tip_rim_rounding_side_hole PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d tip rim rounding side hole: skipped")
