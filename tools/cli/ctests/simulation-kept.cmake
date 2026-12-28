# SPDX-License-Identifier: MIT
# Changing the design from a flow study, results kept and compared, and a
# parameter's range (mitcad#6123), on the pump cli.simulation_pump saves: its
# size changed, two sizes kept, a range over two parameters against the two
# separate solves (tests/opened-design/simulation_kept_pump.json); a range from the command line on the design that test saves. The refusals, undo, the file
# and the other kinds' numbers are core/model/src/simulation/kept_tests.rs's.
if(BUILD_TESTING)
  set(kept_design "${CMAKE_CURRENT_BINARY_DIR}/simulation-kept-pump.mitcad")
  add_test(NAME cli.simulation_kept_pump
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/opened-design/simulation_kept_pump.json"
            --open "${CMAKE_CURRENT_BINARY_DIR}/simulation-pump.mitcad" --save "${kept_design}")
  set_tests_properties(cli.simulation_kept_pump PROPERTIES
    FIXTURES_REQUIRED cli_simulation_pump FIXTURES_SETUP cli_simulation_kept)
  # Two sizes from the command line; the answer has every step's row: its
  # failure, none, and then the size it was solved at (a row that failed is
  # done too, and the exit status is left out with a PASS_REGULAR_EXPRESSION).
  add_test(NAME cli.simulate_range
    COMMAND mitcad-cli simulate "${kept_design}" Sized --range "Size=1:1.1:2")
  set_tests_properties(cli.simulate_range PROPERTIES
    FIXTURES_REQUIRED cli_simulation_kept
    PASS_REGULAR_EXPRESSION
      "\"ended\":\"done\".*\"failure\":null.*\"Size\":1.*\"failure\":null.*\"Size\":1[.]1")
endif()
