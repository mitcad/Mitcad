# SPDX-License-Identifier: MIT
# The reference symmetric circular pattern of an even count (mitcad#5014;
# f3d-circpat-symmetric-test.cmake), found by its content id in
# MITCAD_F3D_MODELS: the pattern parametric and verified against the
# history's bodies, its extra copy on the file's side; skipped without the
# design.
add_test(NAME cli.f3d_circpat_symmetric
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-circpat-symmetric-test.cmake")
set_tests_properties(cli.f3d_circpat_symmetric PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "symmetric circular pattern: skipped")
