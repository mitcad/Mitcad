# SPDX-License-Identifier: MIT
# One more cut, hole or stud on a plate of 500 holes measures only what it
# changes (mitcad#8037): the boundary curves its volume integrals go along are
# counted, as few as on a plate of 100 holes, and the volume its changes add
# up to is the measured one.
target_sources(test_geometry_booleans PRIVATE tests/test_cut_cost_many_holes.cpp)
add_test(NAME geometry.cut_cost_many_holes COMMAND test_geometry_booleans cut_cost_many_holes)
