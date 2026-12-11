# SPDX-License-Identifier: MIT
# Boundary Surface's Fill a Loop over the edges of several surface bodies on
# the reported design of GitHub #1393 (mitcad#4146): rolled back before the
# stitches that sewed the surfaces round its hole into one body, a boundary
# surface over each separate surface's edges along the hole, G1 to the two
# swept surfaces and G0 to the rest, builds one valid face along the hole
# (tangent where G1), and builds the same again after the design is written
# and read. Skipped without `github-1393/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_boundary_bodies_reported.cpp)
add_test(NAME core.boundary_bodies_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/boundary-bodies-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/boundary-bodies-reported-test.cmake")
set_tests_properties(core.boundary_bodies_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "boundary bodies reported: skipped" TIMEOUT 900)
