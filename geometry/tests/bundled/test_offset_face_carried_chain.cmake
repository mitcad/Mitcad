# SPDX-License-Identifier: MIT
# Offset of faces carrying its tangent chain (mitcad#4531): a rib between
# two pockets rounded at their rims and feet, its walls and corner
# roundings offset; the pockets' walls round them follow, the rim and foot
# roundings keep their radius, the top and the floors stay (the plate with
# both pockets grown by the distance). Pockets without those roundings grow
# whole; faces with no direction in common move alone.
target_sources(test_geometry_booleans PRIVATE tests/test_offset_face_carried_chain.cpp)
add_test(NAME geometry.offset_face_carried_chain COMMAND test_geometry_booleans offset_face_carried_chain)
set_tests_properties(geometry.offset_face_carried_chain PROPERTIES TIMEOUT 300)
