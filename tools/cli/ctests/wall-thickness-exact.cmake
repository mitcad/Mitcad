# SPDX-License-Identifier: MIT
# Walls between curved faces with the real kernel (mitcad#8036): five tubes, a
# ball with a hollow, a cone with an even wall, a bent pipe and a tube with its
# bore off its middle give their own wall within 0.000001 mm in print_thickness,
# thickness_analysis and manufacturing_check, and a limit equal to the wall
# marks nothing (tests/wall_thickness_exact.json).
add_test(NAME cli.wall_thickness_exact
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wall_thickness_exact.json")
set_tests_properties(cli.wall_thickness_exact PROPERTIES TIMEOUT 100)
