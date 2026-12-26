# SPDX-License-Identifier: MIT
# A bulge in one knot span of a walked face keeps it off the torus or cylinder
# it otherwise lies on (canonical_walked, mitcad#6818).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_walked_face_bulge.cpp)
add_test(NAME geometry.walked_face_bulge COMMAND test_geometry_fillet_t_z walked_face_bulge)
# (Traced, which changes no result: the log says how near the nearest surface lies.)
set_tests_properties(geometry.walked_face_bulge PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
