# SPDX-License-Identifier: MIT
# A rounding where two walls of a thickened, stitched extrude-and-sweep
# meet (mitcad#3711, GitHub #1283): the arc surface, a piece of its circle
# swept along a spline path (and along two arcs), stitched at 0.01 mm,
# thickened 4 mm to either side, each wall corner rounded 6: every edge's
# 3D curve within 0.01 mm of its curves on its faces after each step, the
# rounding one valid solid.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_thickened_sweep_wall.cpp)
add_test(NAME geometry.fillet_thickened_sweep_wall COMMAND test_geometry_fillet_t_z fillet_thickened_sweep_wall)
set_tests_properties(geometry.fillet_thickened_sweep_wall PROPERTIES TIMEOUT 600)
