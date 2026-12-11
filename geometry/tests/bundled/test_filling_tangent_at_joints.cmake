# SPDX-License-Identifier: MIT
# Patch at G1 and the corner patches' filling keep their tangency next to a
# sharp turn of a tangent boundary, two arcs meeting in line and bending
# opposite ways (mitcad#4222): the normal within 0.005 rad of the faces
# beside the arcs for Patch, within the corner patch's angle for the corner
# patches' filling, where the filling without the kept tangency turns it
# by more near the joint.
target_sources(test_geometry_surfaces PRIVATE tests/test_filling_tangent_at_joints.cpp)
add_test(NAME geometry.filling_tangent_at_joints COMMAND test_geometry_surfaces filling_tangent_at_joints)
