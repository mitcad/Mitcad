# SPDX-License-Identifier: MIT
# One of the two edges of a boss's foot at a ridge, or of a hole's mouth in a
# valley, chamfered and rounded alone, wherever the boss's seam lies, with the
# port's patch 7150 (mitcad#7150).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_one_edge_at_ridge_or_valley.cpp)
add_test(NAME geometry.chamfer_one_edge_at_ridge_or_valley
         COMMAND test_geometry_chamfer chamfer_one_edge_at_ridge_or_valley)
set_tests_properties(geometry.chamfer_one_edge_at_ridge_or_valley PROPERTIES TIMEOUT 120)
