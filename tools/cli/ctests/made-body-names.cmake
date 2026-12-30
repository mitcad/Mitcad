# SPDX-License-Identifier: MIT
# What is picked on a body joined with both halves of a split body of another
# component, on the real kernel, which numbers the two cut faces of one name
# (mitcad#7702): planes on both, a rounding of one's edge and the rounding's
# axis stay in place through Discard History and Save Component as Design with
# Replace. Writes the component's design to its own working directory.
set(made_body_names "${CMAKE_CURRENT_BINARY_DIR}/made-body-names")
file(MAKE_DIRECTORY "${made_body_names}")
add_test(NAME cli.made_body_names
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/made_body_names.json")
set_tests_properties(cli.made_body_names PROPERTIES WORKING_DIRECTORY "${made_body_names}" TIMEOUT 100)
