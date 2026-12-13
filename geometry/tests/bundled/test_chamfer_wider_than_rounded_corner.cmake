# SPDX-License-Identifier: MIT
# A chamfer whose chain runs round a rounded corner smaller than its
# distance: refused with the largest distance that fits, built clean where
# it fits (mitcad#4563).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_wider_than_rounded_corner.cpp)
add_test(NAME geometry.chamfer_wider_than_rounded_corner
  COMMAND test_geometry_chamfer chamfer_wider_than_rounded_corner)
set_tests_properties(geometry.chamfer_wider_than_rounded_corner PROPERTIES TIMEOUT 600)
