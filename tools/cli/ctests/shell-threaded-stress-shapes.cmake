# SPDX-License-Identifier: MIT
# Shell of threaded rods in the shapes of the thread stress items
# (mitcad#3787), on rods 3 mm long: a notch on the rim beside the seam and a
# blind hole closed over beside the side, under a thread the wall follows
# (tests/shell_threaded_stress_shapes.json).
add_test(NAME cli.shell_threaded_stress_shapes
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_threaded_stress_shapes.json")
set_tests_properties(cli.shell_threaded_stress_shapes PROPERTIES TIMEOUT 120)
