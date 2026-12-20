# SPDX-License-Identifier: MIT
# A pocket's rim rounded with a radius larger than a face beside it leaves
# room for: a pocket shallower than the radius and a neighbouring pocket
# nearer than it, refused in words naming the face's end and the radius that
# fits, never the corner's failure, where the geometry kernel fails; the
# pockets the kernel builds today stay built (mitcad#5723).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_pocket_wall_room.cpp)
add_test(NAME geometry.fillet_pocket_wall_room COMMAND test_geometry_fillet_o_s fillet_pocket_wall_room)
set_tests_properties(geometry.fillet_pocket_wall_room PROPERTIES TIMEOUT 600)
