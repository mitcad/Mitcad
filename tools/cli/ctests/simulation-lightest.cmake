# SPDX-License-Identifier: MIT
# The target Lightest (mitcad#6645) on the real kernel and mesher, on arms
# that hold twice their load (tests/simulation-lightest/): cli.simulation_lightest
# finds the lightest shape and makes it a body, cli.simulation_lightest_print
# opens that design, finds the lightest print of an arm that goes on beyond its
# load, so that zones save plastic on any mesh, and takes its zones into the
# print settings, and cli.simulation_lightest_reopened reads both
# studies back. Clashing settings are refused in words. Two solves, two tests
# (mitcad#7197): each stays under 100 s on a busy machine.
set(lightest_scripts "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation-lightest")
set(lightest_shape "${CMAKE_CURRENT_BINARY_DIR}/simulation-lightest-shape.mitcad")
set(lightest_print "${CMAKE_CURRENT_BINARY_DIR}/simulation-lightest.mitcad")
add_test(NAME cli.simulation_lightest
  COMMAND mitcad-cli run "${lightest_scripts}/shape.json" --save "${lightest_shape}")
# What each body of the search gave and how long it took, in the test's log.
set_tests_properties(cli.simulation_lightest PROPERTIES
  FIXTURES_SETUP cli_simulation_lightest_shape ENVIRONMENT "MITCAD_SOLVE_STAGES=1")
add_test(NAME cli.simulation_lightest_print
  COMMAND mitcad-cli run "${lightest_scripts}/print.json" --open "${lightest_shape}" --save "${lightest_print}")
set_tests_properties(cli.simulation_lightest_print PROPERTIES
  FIXTURES_REQUIRED cli_simulation_lightest_shape FIXTURES_SETUP cli_simulation_lightest)
add_test(NAME cli.simulation_lightest_reopened
  COMMAND mitcad-cli run "${lightest_scripts}/reopened.json" --open "${lightest_print}")
set_tests_properties(cli.simulation_lightest_reopened PROPERTIES FIXTURES_REQUIRED cli_simulation_lightest)

# The settings of both studies through a script
# (tests/simulation_lightest_settings.json, script-round-trip-tests.cmake): it
# passes only when the script made both studies again, as one that leaves a
# study out would still find the rest the same. (The property is a list: a
# semicolon in the words would make two expressions of them, either enough.)
mitcad_script_round_trip(simulation_lightest_settings)
set_tests_properties(cli.script_round_trip.simulation_lightest_settings PROPERTIES
  PASS_REGULAR_EXPRESSION "faces the same, simulation studies the same: 2")
