# SPDX-License-Identifier: MIT
# Thicken of the surface loft with four rails of the reported design of
# GitHub #1778 (mitcad#5672): Body2 thickened by 1 mm (New Body), not
# symmetric and symmetric, previewed within the normal time as valid solids
# of the sheet's area times the thickness; also with the loft's two Sketch1
# rails alone. Its preview ran into the kernel's time limit before. Runs
# with Thicken's trace on. Skipped without `github-1778/` under
# MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_thicken_rails_reported.cpp)
add_test(NAME core.thicken_rails_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/thicken-rails-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/thicken-rails-reported-test.cmake")
set_tests_properties(core.thicken_rails_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "thicken rails reported: skipped" TIMEOUT 720)
