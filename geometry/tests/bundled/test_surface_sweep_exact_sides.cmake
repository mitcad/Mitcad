# SPDX-License-Identifier: MIT
# Surface Sweep along a path in no plane (mitcad#5971): the sides along its
# lines and arcs on exact cylinders, tori, planes and cones, B-splines only
# along a blend, one side per piece and curve; the parallel orientation and
# a path in one plane as before.
target_sources(test_geometry_surfaces PRIVATE tests/test_surface_sweep_exact_sides.cpp)
add_test(NAME geometry.surface_sweep_exact_sides COMMAND test_geometry_surfaces surface_sweep_exact_sides)
set_tests_properties(geometry.surface_sweep_exact_sides PROPERTIES TIMEOUT 300)
