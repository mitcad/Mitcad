# SPDX-License-Identifier: MIT
# A strip 1 wide rounded with 0.5 along both its long edges, a full round
# whose two quarter cylinders are joined into the file's half cylinder in
# all four places, and the next rounding over it (mitcad#4762,
# mitcad#4850, mitcad#5267; f3d-full-round-strip-test.cmake), the design
# found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS:
# Fillet9 and Fillet10 parametric and verified with their states' face
# counts, nothing falling back, the final body the file's 152 faces;
# skipped without the design.
add_test(NAME cli.f3d_full_round_strip
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-full-round-strip-test.cmake")
set_tests_properties(cli.f3d_full_round_strip PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d full round strip: skipped")
