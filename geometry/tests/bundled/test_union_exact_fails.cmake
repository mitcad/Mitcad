# SPDX-License-Identifier: MIT
# A union that OCCT ends with an error goes on to the larger shape first and
# the fuzzy values and, of many shapes, to the unions of its halves, within a
# bound; one that still fails lists the shapes it
# could not join (mitcad#6829).
target_sources(test_geometry_booleans PRIVATE tests/test_union_exact_fails.cpp)
add_test(NAME geometry.union_exact_fails COMMAND test_geometry_booleans union_exact_fails)
