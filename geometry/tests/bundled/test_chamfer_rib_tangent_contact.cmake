# SPDX-License-Identifier: MIT
# A chamfer whose contact touches an arc of its face at one point: ribs
# chamfered by as much as they stand out of a cylinder, their bottoms left
# as two slivers meeting at that point (mitcad#5839).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_rib_tangent_contact.cpp)
add_test(NAME geometry.chamfer_rib_tangent_contact COMMAND test_geometry_chamfer chamfer_rib_tangent_contact)
set_tests_properties(geometry.chamfer_rib_tangent_contact PROPERTIES TIMEOUT 600)
