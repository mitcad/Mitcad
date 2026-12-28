# SPDX-License-Identifier: MIT
# A square coil's groove cut through a tube, then a bore of the groove
# bottom's radius through it: the band on that cylinder, the groove's bottom
# in whole turns and the bore's wall between them, is one face closed round
# the axis, the body valid and its volume that of the tube left (mitcad#4611).
target_sources(test_geometry_loft_shell PRIVATE tests/test_join_coil_band.cpp)
add_test(NAME geometry.join_coil_band COMMAND test_geometry_loft_shell join_coil_band)
set_tests_properties(geometry.join_coil_band PROPERTIES TIMEOUT 300)
