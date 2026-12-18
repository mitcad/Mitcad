# SPDX-License-Identifier: MIT
# A hole's rim chamfered where a rib stands across the hole: the rim's two
# arcs, each ending at both ends against one of the rib's walls, bevelled
# at once and ended on the walls' planes, the volume exact (mitcad#4896);
# again with the hole's seam on one arc, which is then two edges
# (mitcad#5077).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_hole_rim_across_rib.cpp)
add_test(NAME geometry.chamfer_hole_rim_across_rib COMMAND test_geometry_chamfer chamfer_hole_rim_across_rib)
set_tests_properties(geometry.chamfer_hole_rim_across_rib PROPERTIES TIMEOUT 120)
