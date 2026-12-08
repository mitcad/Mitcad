# SPDX-License-Identifier: MIT
# A rod threaded M1x0.25 shelled 0.1 inside, thinner than the thread is deep
# (mitcad#3733): the void's faces along the thread lie 0.1 from the thread,
# the void is the exact offset's (right- and left-hand, two starts), and a
# wall that leaves no core is refused.
target_sources(test_geometry_loft_shell PRIVATE tests/test_threaded_shell.cpp)
add_test(NAME geometry.threaded_shell COMMAND test_geometry_loft_shell threaded_shell)
set_tests_properties(geometry.threaded_shell PROPERTIES TIMEOUT 300)
