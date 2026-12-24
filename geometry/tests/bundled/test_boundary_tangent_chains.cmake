# SPDX-License-Identifier: MIT
# Boundary Surface through chains of tangent curves (mitcad#5969): the
# reported network of two line-arc-line chains is not C0, runs through its
# curves, offsets by 0.01 and 2 mm and thickens by 2 mm; a one-way surface
# through the chains is not C0; chains with a corner keep it, refused by
# Offset Surface and Thicken for the crease.
target_sources(test_geometry_surfaces PRIVATE tests/test_boundary_tangent_chains.cpp)
add_test(NAME geometry.boundary_tangent_chains COMMAND test_geometry_surfaces boundary_tangent_chains)
