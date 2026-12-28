# SPDX-License-Identifier: MIT
# The end faces of sweeps and pipes along one arc whose profile reaches past
# the arc's axis (mitcad#7053): the start's name only in the start plane and
# the end's only in the end plane, the numbers both ends had under one name
# kept beside them, and the volume and the faces of the two sides turned and
# fused.
target_sources(test_geometry_loft_shell PRIVATE tests/test_sweep_ends_past_bend_axis.cpp)
add_test(NAME geometry.sweep_ends_past_bend_axis COMMAND test_geometry_loft_shell sweep_ends_past_bend_axis)
set_tests_properties(geometry.sweep_ends_past_bend_axis PROPERTIES TIMEOUT 100)
