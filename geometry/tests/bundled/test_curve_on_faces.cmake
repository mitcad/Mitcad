# SPDX-License-Identifier: MIT
# Curves across several faces (mitcad#4640): a curve over a plane and two
# cylinders meeting it smoothly, over two coplanar faces and over a box's
# sharp edge, one curve on the faces, smooth to curvature along the faces
# where it crosses, folded over the sharp edge, a pipe's path; faces that do
# not meet and points on faces that share no edge refused.
target_sources(test_geometry_surfaces PRIVATE tests/test_curve_on_faces.cpp)
add_test(NAME geometry.curve_on_faces COMMAND test_geometry_surfaces curve_on_faces)
