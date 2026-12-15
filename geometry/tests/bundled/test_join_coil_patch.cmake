# SPDX-License-Identifier: MIT
# A square coil's groove cut into a rod, then a pocket of the ring between
# the groove's sides over part of a turn where the groove crosses it once:
# on each side's cylinder the groove's side and the pocket's wall are one
# face that is not closed round the axis, with the pieces' area, the body
# valid and its volume as before the join (mitcad#4692).
target_sources(test_geometry_loft_shell PRIVATE tests/test_join_coil_patch.cpp)
add_test(NAME geometry.join_coil_patch COMMAND test_geometry_loft_shell join_coil_patch)
set_tests_properties(geometry.join_coil_patch PROPERTIES TIMEOUT 300)
