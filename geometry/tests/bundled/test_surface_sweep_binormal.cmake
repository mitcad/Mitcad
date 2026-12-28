# SPDX-License-Identifier: MIT
# Surface Sweep of curves with a fixed binormal (mitcad#6994): an open chain
# stays level along a sloped path, a closed one sweeps the walls of the same
# profile's solid sweep; refused at corners and along the binormal; without a
# binormal as before.
target_sources(test_geometry_surfaces PRIVATE tests/test_surface_sweep_binormal.cpp)
add_test(NAME geometry.surface_sweep_binormal COMMAND test_geometry_surfaces surface_sweep_binormal)
set_tests_properties(geometry.surface_sweep_binormal PROPERTIES TIMEOUT 100)
