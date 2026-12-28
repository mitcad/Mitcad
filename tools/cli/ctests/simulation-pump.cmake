# SPDX-License-Identifier: MIT
# Pump studies (mitcad#6075): a measured pump's impeller modelled as seven
# bodies on the real kernel, its numbers read off them, and its flow, head,
# efficiency and shaft power with a given and an assumed casing
# (tests/simulation_pump.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_pump
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_pump.json"
            --save "${CMAKE_CURRENT_BINARY_DIR}/simulation-pump.mitcad")
  # Its design is that of cli.simulation_kept_pump too (mitcad#6123).
  set_tests_properties(cli.simulation_pump PROPERTIES FIXTURES_SETUP cli_simulation_pump)
endif()
