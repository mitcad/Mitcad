# SPDX-License-Identifier: MIT
# Helices of 33 and 38 turns of a profile with corners, which needed more
# pieces along the helix than OCCT's pipe shell allows (mitcad#7887): valid,
# of the profile's area times the length, the end turned by the turns. A steep
# helix of a tilted profile starts at the profile. A spring whose profile lies on
# a plane through the axis, 74 turns.
# A surface helix of 38.5 turns, a sweep and a pipe along a Helix Curve of 120
# (mitcad#7890).
target_sources(test_geometry_base PRIVATE tests/test_helix_many_turns.cpp)
add_test(NAME geometry.helix_many_turns COMMAND test_geometry_base helix_many_turns)
set_tests_properties(geometry.helix_many_turns PROPERTIES TIMEOUT 100)
