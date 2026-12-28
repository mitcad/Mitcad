# SPDX-License-Identifier: MIT
# A walked face whose long contact runs through its knot spans at another
# speed each goes on its torus: the volume before and after is measured span
# by span (canonical_walked, mitcad#7186, GitHub #1886).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_walked_face_uneven_contact.cpp)
add_test(NAME geometry.walked_face_uneven_contact COMMAND test_geometry_fillet_t_z walked_face_uneven_contact)
# (Traced, which changes no result: the log says why a face was refused.)
set_tests_properties(geometry.walked_face_uneven_contact PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
