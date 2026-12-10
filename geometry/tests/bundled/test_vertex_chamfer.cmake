# SPDX-License-Identifier: MIT
# Vertex chamfers: corners of a solid cut off by the triangle through points
# on their three edges, the rest of the edges left sharp; refusals that name
# the vertex and change nothing (mitcad#3943).
target_sources(test_geometry_chamfer PRIVATE tests/test_vertex_chamfer.cpp)
add_test(NAME geometry.vertex_chamfer COMMAND test_geometry_chamfer vertex_chamfer)
