# SPDX-License-Identifier: MIT
# A square notch cut through a hollowed block's wall into its void, the top's
# outer loop rounded with a variable radius larger than the top is thick
# (mitcad#3500, the stress corpus' hollowed items of the "fillet wider than
# the face" group): the back edge's rounding takes the back face away and
# meets the void's ceiling beyond it; one body.
add_test(NAME cli.fillet_square_notch_variable_hollowed
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_square_notch_variable_hollowed.json")
set_tests_properties(cli.fillet_square_notch_variable_hollowed PROPERTIES TIMEOUT 300)
