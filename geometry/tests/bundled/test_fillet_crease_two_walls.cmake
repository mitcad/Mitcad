# SPDX-License-Identifier: MIT
# A concave crease rounded up to its ends, where the boss's end plane and
# the bar's slanted end meet: the rounding ended on the end plane and on
# the slanted end's plane where that lies inside it (cut back to it at one
# end over the bar, at the other over the boss, carried on down to it over
# the bar), the volume exact (mitcad#4033).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_crease_two_walls.cpp)
add_test(NAME geometry.fillet_crease_two_walls COMMAND test_geometry_fillet_o_s fillet_crease_two_walls)
set_tests_properties(geometry.fillet_crease_two_walls PROPERTIES TIMEOUT 300)
