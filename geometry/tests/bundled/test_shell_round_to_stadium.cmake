# SPDX-License-Identifier: MIT
# Shell of a tube, a merged loft from its circle to a stadium and the stadium
# extruded on (mitcad#6146, OCCT port patch 6146), 2 mm inside, Sharp,
# both ends or the top alone removed: the loft's edges with the tube and with
# the stadium turn from concave to convex, each at four points. One
# valid solid by the geometry kernel's own offset, the ends open, the walls'
# distance and the exact volume; one body whose edge turns 0.026 mm beside a
# corner, 1 mm inside, and Rounded the first body, 2 and 1 mm inside, one with
# a tube of radius 60 (mitcad#7260) and those with a shorter stadium
# (mitcad#7284, mitcad#7352).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_round_to_stadium.cpp)
add_test(NAME geometry.shell_round_to_stadium COMMAND test_geometry_loft_shell shell_round_to_stadium)
set_tests_properties(geometry.shell_round_to_stadium PROPERTIES TIMEOUT 300)
