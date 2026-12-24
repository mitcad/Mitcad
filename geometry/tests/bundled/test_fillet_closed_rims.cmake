# SPDX-License-Identifier: MIT
# The top rims of three holes through a plate rounded together, each rim a
# closed edge (mitcad#5977): one valid closed solid, the volume removed exact
# by Pappus. Run with MITCAD_TRACE_END_PLANES: the search for end planes a
# rounding ran past must not take a closed rim for a chain's end.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_closed_rims.cpp)
add_test(NAME geometry.fillet_closed_rims COMMAND test_geometry_fillet_a_e fillet_closed_rims)
set_tests_properties(geometry.fillet_closed_rims PROPERTIES TIMEOUT 300 ENVIRONMENT "MITCAD_TRACE_END_PLANES=1"
                     FAIL_REGULAR_EXPRESSION "end planes: end of edge")
