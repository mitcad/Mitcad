# SPDX-License-Identifier: MIT
# A chamfer whose chain stops at a vertex though its two faces run on past it
# nearly tangent, with the port's patch 6388 (mitcad#6388).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_faces_run_on_tangent.cpp)
add_test(NAME geometry.chamfer_faces_run_on_tangent COMMAND test_geometry_chamfer chamfer_faces_run_on_tangent)
set_tests_properties(geometry.chamfer_faces_run_on_tangent PROPERTIES TIMEOUT 60)
