# SPDX-License-Identifier: MIT
# A full round's two quarter cylinders, meeting along the middle line of
# the strip it used up, joined into one half cylinder also where that line
# ends between two faces on two planes (mitcad#4762).
target_sources(test_geometry_booleans PRIVATE tests/test_join_full_round_middle.cpp)
add_test(NAME geometry.join_full_round_middle COMMAND test_geometry_booleans join_full_round_middle)
