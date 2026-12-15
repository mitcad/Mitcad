# SPDX-License-Identifier: MIT
# A pigtail spring on the reported design of MitCad Cloud feedback report
# 1802 (mitcad#4568): Sketch1's arc, BlendCurve1 and HelixCurve1 joined with
# Composite Curve, the arc picked first, make one open chain that starts at
# the arc's free end; Sketch2's 5 mm circle swept along it is one solid
# that covers the whole chain (its volume the circle's area times the
# chain's length, from below the arc's plane to above the helix's top).
# Skipped without `cloud-1802/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_spring_path_reported.cpp)
add_test(NAME core.spring_path_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/spring-path-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/spring-path-reported-test.cmake")
set_tests_properties(core.spring_path_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "spring path reported: skipped" TIMEOUT 900)
