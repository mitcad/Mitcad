# SPDX-License-Identifier: MIT
# A chamfer with Tangent Chain off wider than the rounded corners its
# edge's chain runs on into: the bevel's plane carried on past them, and
# the reported rounding after it (GitHub #1216, mitcad#3595).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_past_rounded_corners.cpp)
add_test(NAME geometry.chamfer_past_rounded_corners COMMAND test_geometry_chamfer chamfer_past_rounded_corners)
set_tests_properties(geometry.chamfer_past_rounded_corners PROPERTIES TIMEOUT 600)
