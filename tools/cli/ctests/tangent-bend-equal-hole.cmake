# SPDX-License-Identifier: MIT
# A bend that starts tangent to a round hole of its own diameter, a swept tee
# (mitcad#7878), with the real kernel: cut by a Revolve as reported, by a Pipe
# and by a Sweep, from the box's face and from inside the hole, and the two
# tubes joined. Each is one valid solid of the exact volume. The sizes that lost a
# part of the body in silence are in geometry.port.7878.
add_test(NAME cli.tangent_bend_equal_hole
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/tangent_bend_equal_hole.json")
set_tests_properties(cli.tangent_bend_equal_hole PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_BOOLEAN_TRACE=1")
