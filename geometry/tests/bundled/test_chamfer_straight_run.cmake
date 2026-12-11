# SPDX-License-Identifier: MIT
# A wall's top edge chamfered along its whole line, across a wedge where an
# earlier bevel of a pocket's rim reaches the side: one bevel in one plane
# (mitcad#4224).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_straight_run.cpp)
add_test(NAME geometry.chamfer_straight_run COMMAND test_geometry_chamfer chamfer_straight_run)
set_tests_properties(geometry.chamfer_straight_run PROPERTIES TIMEOUT 60)
