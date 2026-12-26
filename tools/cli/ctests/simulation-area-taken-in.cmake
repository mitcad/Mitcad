# SPDX-License-Identifier: MIT
# A study's load on a sketch's area on the real kernel when the sketch goes
# with its component's features (mitcad#6653): Save Component as Design with
# Replace and Discard History with Flatten of a component placed twice, each
# solved against the same hand calculation as before it, and undone. Writes
# the component's design to its own working directory.
set(simulation_area_taken_in "${CMAKE_CURRENT_BINARY_DIR}/simulation-area-taken-in")
file(MAKE_DIRECTORY "${simulation_area_taken_in}")
add_test(NAME cli.simulation_area_taken_in
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_area_taken_in.json")
set_tests_properties(cli.simulation_area_taken_in PROPERTIES WORKING_DIRECTORY "${simulation_area_taken_in}")
