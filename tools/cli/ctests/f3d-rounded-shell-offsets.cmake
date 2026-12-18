# SPDX-License-Identifier: MIT
# A rounded inward shell whose inner faces the file stores as offsets with
# approximations up to 0.07 mm off (mitcad#5236;
# f3d-rounded-shell-offsets-test.cmake), the design found by its content
# id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: the offsets made from their
# definitions, Shell2 parametric, its inputs read and verified on the
# file's own state after Fillet6 (which falls back, mitcad#5055); skipped
# without the design.
add_test(NAME cli.f3d_rounded_shell_offsets
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rounded-shell-offsets-test.cmake")
set_tests_properties(cli.f3d_rounded_shell_offsets PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d rounded shell offsets: skipped")
