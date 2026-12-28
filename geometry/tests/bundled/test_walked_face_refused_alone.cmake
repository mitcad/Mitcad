# SPDX-License-Identifier: MIT
# A walked face the converted body is refused for is left as the kernel made
# it, and the walked faces elsewhere on the body still go on their surfaces
# (canonical_walked, mitcad#6647, GitHub #1886).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_walked_face_refused_alone.cpp)
add_test(NAME geometry.walked_face_refused_alone COMMAND test_geometry_fillet_t_z walked_face_refused_alone)
# (Traced, which changes no result: the log says which face was refused and why.)
set_tests_properties(geometry.walked_face_refused_alone PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
