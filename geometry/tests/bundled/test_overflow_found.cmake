# SPDX-License-Identifier: MIT
# What the search past the narrow faces reports, which the tries past the
# narrow faces use to leave out a try that cannot find anything
# (mitcad#4855), that a far edge is measured once for all of them
# (mitcad#6377), that a try takes the spaces and clips the one before it
# made, that what cannot be there is not looked for (mitcad#6557) and that no
# region is cut out of the body twice (mitcad#6440).
target_sources(test_geometry_chamfer PRIVATE tests/test_overflow_found.cpp)
add_test(NAME geometry.overflow_found COMMAND test_geometry_chamfer overflow_found)
set_tests_properties(geometry.overflow_found PROPERTIES TIMEOUT 120)
