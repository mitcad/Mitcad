# SPDX-License-Identifier: MIT
# The fillet's tries past the narrow faces that would only build again what
# a try before them built: a try with walls whose search took no wall, and
# the way past the narrow faces of the only group of edges apart beside
# them (mitcad#5445).
target_sources(test_geometry_chamfer PRIVATE tests/test_narrow_tries_left_out.cpp)
add_test(NAME geometry.narrow_tries_left_out COMMAND test_geometry_chamfer narrow_tries_left_out)
set_tests_properties(geometry.narrow_tries_left_out PROPERTIES TIMEOUT 120)
