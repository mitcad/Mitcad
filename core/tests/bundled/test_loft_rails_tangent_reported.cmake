# SPDX-License-Identifier: MIT
# The surface loft with four rails of the reported design of GitHub #1778
# (mitcad#5697): its faces tangent across every rail (normals within
# 1e-5 rad), the rails on the sheet (the two-rail lofts' rail edges within
# 1e-3 mm of it), Thicken by 1 mm previewed as a valid solid within the
# normal time; the two-rail lofts tangent too. Its faces met at creases of
# up to 24 degrees along the rails before. Runs with the loft's trace of
# its bends on. Skipped without `github-1778/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_loft_rails_tangent_reported.cpp)
add_test(NAME core.loft_rails_tangent_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/loft-rails-tangent-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/loft-rails-tangent-reported-test.cmake")
set_tests_properties(core.loft_rails_tangent_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "loft rails tangent reported: skipped" TIMEOUT 720)
