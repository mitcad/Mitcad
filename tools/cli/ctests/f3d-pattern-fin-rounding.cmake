# SPDX-License-Identifier: MIT
# The copies' rounding of a circular pattern of a nut's fin built at its
# exact size, every group of edges (mitcad#5289;
# f3d-pattern-fin-rounding-test.cmake), the design found by its content id
# in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: the item parametric and
# verified, no rounding try the kernel fails at the exact size and none
# 0.1 % smaller, the item's definition with the fin's rounding evaluated
# within its time; the rounding's inputs, trace and times kept in its work
# folder; skipped without the design.
add_test(NAME cli.f3d_pattern_fin_rounding
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-pattern-fin-rounding"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-pattern-fin-rounding-test.cmake")
set_tests_properties(cli.f3d_pattern_fin_rounding PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d pattern fin rounding: skipped")
