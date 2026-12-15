# SPDX-License-Identifier: MIT
# The tapered Extrude Cut on the reported design of GitHub #1625
# (mitcad#4778): the region of Sketch1 the reporter picked, cut 5 mm up with
# Taper Angle -30 degrees (and -10, -5) previewed within the normal time, the
# tool the volume of the profile's offset integrated over the height (at -30
# ending in the ring's ridge), -45 refused as closing the whole profile,
# -30 committed and recomputed. Its preview ran for over 40 minutes before.
# Skipped without `github-1625/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_extrude_taper_reported.cpp)
add_test(NAME core.extrude_taper_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/extrude-taper-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/extrude-taper-reported-test.cmake")
set_tests_properties(core.extrude_taper_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "extrude taper reported: skipped" TIMEOUT 300)
