# SPDX-License-Identifier: MIT
# A walked face with a short contact beside a cylinder about its axis goes on
# its torus, the contact on the circle where the two touch (canonical_walked,
# mitcad#6647, GitHub #1886).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_walked_face_short_contact.cpp)
add_test(NAME geometry.walked_face_short_contact COMMAND test_geometry_fillet_t_z walked_face_short_contact)
# (Traced, which changes no result: the log says how far the boundary moved.)
set_tests_properties(geometry.walked_face_short_contact PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
