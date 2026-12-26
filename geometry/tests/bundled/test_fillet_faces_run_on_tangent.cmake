# SPDX-License-Identifier: MIT
# A rounding along an edge that ends at a vertex though its two faces run on past
# it nearly tangent, Tangent Chain off and on, with the port's patch 6382 (mitcad#6382).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_faces_run_on_tangent.cpp)
add_test(NAME geometry.fillet_faces_run_on_tangent COMMAND test_geometry_fillet_f_n fillet_faces_run_on_tangent)
