# SPDX-License-Identifier: MIT
# Two half-round pipe rails and twelve pipe ribs joined by two Combines
# (mitcad#8088): every rib in the union of the first rail and the ribs and in
# that with the second rail, and every face covered by the view's mesh. The
# union's trace shows which step went wrong when it fails.
target_sources(test_geometry_booleans PRIVATE tests/test_combine_pipe_ribs.cpp)
target_link_libraries(test_geometry_booleans PRIVATE mitcad_geometry_io)
add_test(NAME geometry.combine_pipe_ribs COMMAND test_geometry_booleans combine_pipe_ribs)
set_tests_properties(geometry.combine_pipe_ribs PROPERTIES TIMEOUT 300 ENVIRONMENT "MITCAD_UNION_TRACE=1")
