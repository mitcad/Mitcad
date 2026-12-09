# SPDX-License-Identifier: MIT
# A hinge barrel's end rim rounded with 0.8 beside the leaf (GitHub #1319,
# mitcad#3796): bodies rebuilt from the report's picture; the rounding is
# valid, one closed solid, without inflated vertex tolerances, named, and
# the same when built again.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_hinge_rim.cpp)
add_test(NAME geometry.fillet_hinge_rim COMMAND test_geometry_fillet_f_n fillet_hinge_rim)
set_tests_properties(geometry.fillet_hinge_rim PROPERTIES TIMEOUT 300)
