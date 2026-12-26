# SPDX-License-Identifier: MIT
# Surface Sweep of curves round a closed path from a place past the path's
# start point (mitcad#7001): an open and a closed chain once round and half
# round a circle and a slot, from the start point and from 0.75 of the path,
# with the same areas and, once round, closed walls; half round each way; and
# along an open path to its end as before.
target_sources(test_geometry_surfaces PRIVATE tests/test_surface_sweep_closed_path.cpp)
add_test(NAME geometry.surface_sweep_closed_path COMMAND test_geometry_surfaces surface_sweep_closed_path)
set_tests_properties(geometry.surface_sweep_closed_path PROPERTIES TIMEOUT 100)
