# SPDX-License-Identifier: MIT
# Extrude with a Profile Offset on the reported design of GitHub #1510
# (mitcad#4364): a new Extrude of the design's circle of diameter 1,
# previewed 0.1 and 0.25 inward and 0.25 outward (the cylinder of the
# offset circle), 0.5 and 0.6 inward refused as leaving nothing, committed
# 0.2 inward and recomputed; no crash (OCCT port patch 4364). Skipped
# without `github-1510/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_profile_offset_reported.cpp)
add_test(NAME core.profile_offset_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/profile-offset-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/profile-offset-reported-test.cmake")
set_tests_properties(core.profile_offset_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "profile offset reported: skipped" TIMEOUT 300)
