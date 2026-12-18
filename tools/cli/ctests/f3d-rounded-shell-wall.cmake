# SPDX-License-Identifier: MIT
# A rounded inward shell whose wall the file stores with a face the other
# way round (mitcad#5204; f3d-rounded-shell-wall-test.cmake), the design
# found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Shell2
# parametric and verified on the file's own state after Fillet6 (which
# falls back, mitcad#5055), its inputs, change, note and the final body's
# deviation printed; skipped without the design.
add_test(NAME cli.f3d_rounded_shell_wall
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rounded-shell-wall-test.cmake")
set_tests_properties(cli.f3d_rounded_shell_wall PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d rounded shell wall: skipped")
