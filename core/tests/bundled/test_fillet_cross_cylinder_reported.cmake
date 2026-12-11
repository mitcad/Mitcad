# SPDX-License-Identifier: MIT
# The rounding where the cross cylinder meets the rounded web, on the
# reporter's design of GitHub #1421 (mitcad#4242, a follow-up of
# mitcad#4091): the design's Fillet2 at its radius 3, as saved (one edge,
# Tangent Chain) and edited to the junction on either side alone and on
# both: built, one valid closed solid, the junction's edges rounded away by
# one strip of faces per side, none beyond a ball's reach of those edges,
# the same material on either side. The design is found by its content id
# (tests/fillet-cross-cylinder-reported-test.cmake); skipped without
# `github-1421/` under MITCAD_MITCAD_REPORTED. The part rebuilt from the
# report's pictures is geometry.fillet_cross_cylinder_web.
target_sources(test_core_bridge PRIVATE tests/test_fillet_cross_cylinder_reported.cpp)
add_test(NAME core.fillet_cross_cylinder_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-cross-cylinder-reported-test.cmake")
set_tests_properties(core.fillet_cross_cylinder_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet cross cylinder reported: skipped" TIMEOUT 900)
