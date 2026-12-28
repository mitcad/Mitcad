# SPDX-License-Identifier: MIT
# Boundary Surface leaving a plane at right angles along a curve in it
# (mitcad#6981): a loft and a network through arcs, G1 and G2, leave the
# plane along its normal at every station and keep their curves; a loop is
# filled square to the plane; a curve off its plane, an askew crossing line
# and a surface in the plane are refused in words.
target_sources(test_geometry_surfaces PRIVATE tests/test_boundary_normal_plane.cpp)
add_test(NAME geometry.boundary_normal_plane COMMAND test_geometry_surfaces boundary_normal_plane)
