# SPDX-License-Identifier: MIT
# The rounding of a cross boss's base whose top touches a rounded rim, on
# the reporter's design of MitCad Cloud report 1663 (mitcad#4337): a Fillet
# of radius 3 added at the end of the timeline, of the whole junction, of
# each half and of each edge alone (Tangent Chain): built, one valid closed
# solid, the junction's edges rounded away by one strip of faces, none
# beyond a ball's reach of those edges, the same material for every pick.
# The archive and the design in it are found by their content ids
# (tests/fillet-cross-boss-reported-test.cmake); skipped without
# `cloud-1663/` under MITCAD_MITCAD_REPORTED. The part rebuilt from the
# report's drawing is the second test of geometry.port.4147.
target_sources(test_core_bridge PRIVATE tests/test_fillet_cross_boss_reported.cpp)
add_test(NAME core.fillet_cross_boss_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-cross-boss-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-cross-boss-reported-test.cmake")
set_tests_properties(core.fillet_cross_boss_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet cross boss reported: skipped" TIMEOUT 900)
