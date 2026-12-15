# SPDX-License-Identifier: MIT
# The view's meshes of a face whose boundary alone is over the face bound:
# a thread flank of 150 turns, its helix edges cut by their size
# (mitcad#4726).
target_sources(test_geometry_base PRIVATE tests/test_mesh_long_boundaries.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io)
add_test(NAME geometry.mesh_long_boundaries COMMAND test_geometry_base mesh_long_boundaries)
set_tests_properties(geometry.mesh_long_boundaries PROPERTIES TIMEOUT 300)
