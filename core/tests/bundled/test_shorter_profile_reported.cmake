# SPDX-License-Identifier: MIT
# A Build profile shortened under a sketch that uses it, on the reported
# design of MitCad Cloud feedback report 1698 (mitcad#4410): with the
# profile 195 mm long, as saved, 250 mm and 195 mm again, Extrude1 makes the
# tube alone (not a flat bar of the face's leftover beside it), Extrude2
# computes, and no feature fails but Joint4 telling that its edge is
# ambiguous (mitcad#1612). Skipped without `cloud-1698/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_shorter_profile_reported.cpp)
add_test(NAME core.shorter_profile_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/shorter-profile-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/shorter-profile-reported-test.cmake")
set_tests_properties(core.shorter_profile_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "shorter profile reported: skipped" TIMEOUT 900)
