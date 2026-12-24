# SPDX-License-Identifier: MIT
# Changing the design from a flow study, results kept and compared, and a
# parameter's range (mitcad#6123), on the designs the studies' own tests
# save: a propeller with a parametric pitch, its rows against five separate
# solves, saved and opened again (tests/simulation_kept_propeller.json,
# tests/simulation_kept_propeller_reopened.json) and its range from the
# command line; and shortly a pump, an aircraft and an airflow
# (tests/simulation_kept_<study>.json).
if(BUILD_TESTING)
  set(kept_design "${CMAKE_CURRENT_BINARY_DIR}/simulation-kept-propeller.mitcad")
  add_test(NAME cli.simulation_kept_propeller
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_kept_propeller.json"
            --open "${CMAKE_CURRENT_BINARY_DIR}/simulation-propeller.mitcad" --save "${kept_design}")
  set_tests_properties(cli.simulation_kept_propeller PROPERTIES
    FIXTURES_REQUIRED cli_simulation_propeller FIXTURES_SETUP cli_simulation_kept)
  add_test(NAME cli.simulation_kept_propeller_reopened
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_kept_propeller_reopened.json"
            --open "${kept_design}")
  # Two pitches from the command line; the answer has every step's row.
  add_test(NAME cli.simulate_range
    COMMAND mitcad-cli simulate "${kept_design}" Pitched --range "Pitch=120 mm:150 mm:2")
  set_tests_properties(cli.simulate_range PROPERTIES
    PASS_REGULAR_EXPRESSION "\"ended\":\"done\"")
  set_tests_properties(cli.simulation_kept_propeller_reopened cli.simulate_range PROPERTIES
    FIXTURES_REQUIRED cli_simulation_kept)
  add_test(NAME cli.simulation_kept_pump
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_kept_pump.json"
            --open "${CMAKE_CURRENT_BINARY_DIR}/simulation-pump.mitcad")
  set_tests_properties(cli.simulation_kept_pump PROPERTIES FIXTURES_REQUIRED cli_simulation_pump)
  add_test(NAME cli.simulation_kept_aircraft
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_kept_aircraft.json"
            --open "${CMAKE_CURRENT_BINARY_DIR}/simulation-aerodynamics.mitcad")
  set_tests_properties(cli.simulation_kept_aircraft PROPERTIES FIXTURES_REQUIRED cli_simulation_aerodynamics)
  add_test(NAME cli.simulation_kept_airflow
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_kept_airflow.json")
endif()
