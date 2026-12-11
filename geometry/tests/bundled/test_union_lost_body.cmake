# SPDX-License-Identifier: MIT
# A union that lost a body lists it in its error, with a point inside it,
# and blocks set into pockets on a hemisphere shell's rim (one a mirrored
# copy) join one by one (mitcad#4219).
target_sources(test_geometry_booleans PRIVATE tests/test_union_lost_body.cpp)
add_test(NAME geometry.union_lost_body COMMAND test_geometry_booleans union_lost_body)
