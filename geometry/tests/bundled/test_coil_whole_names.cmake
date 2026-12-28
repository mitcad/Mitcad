# SPDX-License-Identifier: MIT
# A triangular coil with its sides' whole names beside their pieces': joined
# to a cylinder, copied about the axis and slotted, its crest rounded before
# the slot or not, the whole names and their numbers are those of a coil swept
# with whole sides (mitcad#7056); without them, no such name, and its copies'
# faces are whole after a join.
target_sources(test_geometry_loft_shell PRIVATE tests/test_coil_whole_names.cpp)
add_test(NAME geometry.coil_whole_names COMMAND test_geometry_loft_shell coil_whole_names)
set_tests_properties(geometry.coil_whole_names PROPERTIES TIMEOUT 300)
