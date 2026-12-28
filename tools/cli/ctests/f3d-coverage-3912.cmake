# SPDX-License-Identifier: MIT
# The surface loft design of the import coverage run of 8.12.2026 that came
# in worse than on 6.12.2026 (mitcad#3912; f3d-coverage-3912-test.cmake),
# found by its content id in MITCAD_F3D_MODELS: fully parametric with the
# replay matching the file; skipped without it.
add_test(NAME cli.f3d_coverage_3912
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-coverage-3912-test.cmake")
set_tests_properties(cli.f3d_coverage_3912 PROPERTIES TIMEOUT 300
  REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/f3d-design-rows.cmake"
  SKIP_REGULAR_EXPRESSION "f3d coverage 3912: skipped")
