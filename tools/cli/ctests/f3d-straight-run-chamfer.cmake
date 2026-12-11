# SPDX-License-Identifier: MIT
# A wall's outer edge chamfered along its whole line across wedges left by
# earlier bevels (mitcad#4224; f3d-straight-run-chamfer-test.cmake), the
# design found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS:
# Chamfer3 verified; skipped without the design.
add_test(NAME cli.f3d_straight_run_chamfer
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-straight-run-chamfer-test.cmake")
set_tests_properties(cli.f3d_straight_run_chamfer PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d straight run chamfer: skipped")
