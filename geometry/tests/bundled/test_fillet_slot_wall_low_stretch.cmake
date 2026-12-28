# SPDX-License-Identifier: MIT
# A slot's floor edges rounded where a pocket across its start leaves the
# walls only 5 high over a short stretch (GitHub #799, mitcad#2697): the right
# one at 5 and both at 7, one valid closed solid, no step along the wall at
# the pocket floor's level, the sections across the slot and through the walls
# exact; the same on a round body with a curved pocket wall and a slot running
# out through its side, and a rounding wider than the slot's floor built at
# its size.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_slot_wall_low_stretch.cpp)
target_link_libraries(test_geometry_fillet_o_s PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.fillet_slot_wall_low_stretch COMMAND test_geometry_fillet_o_s fillet_slot_wall_low_stretch)
set_tests_properties(geometry.fillet_slot_wall_low_stretch PROPERTIES TIMEOUT 600)
