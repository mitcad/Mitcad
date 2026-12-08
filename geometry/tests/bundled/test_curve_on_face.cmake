# SPDX-License-Identifier: MIT
# Curves on faces (mitcad#3532): a curve through points on a cylinder's side
# the circle's arc, also across the seam; on a trimmed B-spline face within
# 1e-6 mm of it; refused across a hole; offsets along a cylinder, a box's
# top and a sphere, either way, and their refusals; offsets of sources with
# corners, cut where they cross or rounded, open and closed.
target_sources(test_geometry_surfaces PRIVATE tests/test_curve_on_face.cpp)
add_test(NAME geometry.curve_on_face COMMAND test_geometry_surfaces curve_on_face)
