# SPDX-License-Identifier: MIT
# The CAD acid tests' acid-5 up to its shell (mitcad#4463): a rounded block
# with a bevel of 0.00002 and a rounding of 0.000025 on two bottom edges
# that meet at a corner rounding, shelled 0.4 inside with the bottom
# removed. The bevel's end vertices got a tolerance of five times its width
# (port patch 3780's ends) and the shell was refused; now one solid in the
# suite's volume window (tests/shell_micro_chamfer_and_rounding_corner.json).
add_test(NAME cli.shell_micro_chamfer_and_rounding_corner
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_micro_chamfer_and_rounding_corner.json")
set_tests_properties(cli.shell_micro_chamfer_and_rounding_corner PROPERTIES TIMEOUT 300)
