# SPDX-License-Identifier: MIT
# Both rims of a plate's side face rounded together wider than half its
# thickness (mitcad#5276): the reported design's plates, symmetric about the
# middle plane; the eight rims of a plate; a result with a rim left sharp
# fails in words.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_plate_rims.cpp)
add_test(NAME geometry.fillet_plate_rims COMMAND test_geometry_fillet_o_s fillet_plate_rims)
set_tests_properties(geometry.fillet_plate_rims PROPERTIES TIMEOUT 300)
