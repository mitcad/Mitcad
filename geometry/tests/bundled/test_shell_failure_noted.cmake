# SPDX-License-Identifier: MIT
# What a shell has failed with while it tries another way is told to what
# stops its thread (mitcad#7098), so that a caller that gives it up at a time
# limit can say it.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_failure_noted.cpp)
add_test(NAME geometry.shell_failure_noted COMMAND test_geometry_loft_shell shell_failure_noted)
set_tests_properties(geometry.shell_failure_noted PROPERTIES TIMEOUT 120)
