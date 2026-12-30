# SPDX-License-Identifier: MIT
# Check Geometry (mitcad#3113): clean bodies and a knife edge without
# findings, a surface body's expected opening apart from a solid's hole,
# gaps between free edges, non-manifold edges and vertices, small and
# collapsed edges and faces, a self-intersecting face, faces through each
# other, a face turned against its neighbours, a solid inside out, gaps
# between two bodies and a face folding over itself (mitcad#3307); a cancel
# stops it wherever it is (mitcad#7139), also inside a long step of the
# kernel, on all its threads (mitcad#7907); the body read only.
target_sources(test_geometry_base PRIVATE tests/test_geometry_check.cpp)
add_test(NAME geometry.geometry_check COMMAND test_geometry_base geometry_check)
set_tests_properties(geometry.geometry_check PROPERTIES TIMEOUT 300)
