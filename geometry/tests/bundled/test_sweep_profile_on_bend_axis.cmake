# SPDX-License-Identifier: MIT
# Sweeps and pipes whose profile reaches exactly to the axis of a circular
# bend of the path (mitcad#6957): a disc cut by a chord on the axis (the
# reported shape), an edge and a corner on the axis, and an edge half a
# thousandth of a micrometer short of it and past it, each one sound solid
# equal to Revolve's of the same profile; between two legs as Pipe; and how
# a profile that reaches a bend's center is measured and refused in words.
target_sources(test_geometry_loft_shell PRIVATE tests/test_sweep_profile_on_bend_axis.cpp)
add_test(NAME geometry.sweep_profile_on_bend_axis COMMAND test_geometry_loft_shell sweep_profile_on_bend_axis)
set_tests_properties(geometry.sweep_profile_on_bend_axis PROPERTIES TIMEOUT 300)
