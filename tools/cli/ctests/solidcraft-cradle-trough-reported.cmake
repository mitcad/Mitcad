# SPDX-License-Identifier: MIT
# GitHub #1531's cradle with its trough filled (mitcad#4447, after
# mitcad#4414), a format-35 .sc design under MITCAD_MITCAD_REPORTED in
# github-1531/: one body of the file's own result's volume (310877.49 mm3
# within 0.01), its four extrudes parametric (the last picked by a
# rectangle's four lines that two other lines cross), the first sketch's
# line angles read, every timeline feature computing
# (solidcraft-cradle-trough-reported-test.cmake; skipped without the file).
add_test(NAME cli.solidcraft_cradle_trough_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-cradle-trough-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-cradle-trough-reported-test.cmake")
set_tests_properties(cli.solidcraft_cradle_trough_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "solidcraft cradle trough reported: skipped" TIMEOUT 600)
