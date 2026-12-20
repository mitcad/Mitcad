# SPDX-License-Identifier: MIT
# A cone's tip in the view's meshes (mitcad#5624): a node at the apex for
# each triangle there with the generator's normal, on the reporter's
# revolved body and the Cone primitive with a top radius of 0; the
# triangles, the other normals and a sphere's poles as they were.
target_sources(test_geometry_base PRIVATE tests/test_apex_normals.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io TKTopAlgo TKPrim TKMesh)
add_test(NAME geometry.apex_normals COMMAND test_geometry_base apex_normals)
set_tests_properties(geometry.apex_normals PROPERTIES TIMEOUT 120)
