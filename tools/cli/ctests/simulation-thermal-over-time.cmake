# SPDX-License-Identifier: MIT
# A thermal study over time (mitcad#6152) on the real kernel: a small cube
# cooling in air as an exponential, its checks and refusals, the temperatures
# at a chosen time, the time to reach one, a condition switched off, a start
# from a steady study and a thermal stress study at a chosen time
# (tests/simulation_thermal_over_time.json); then the saved design from the
# command line, its VTK file at a time and its report.
if(BUILD_TESTING)
  set(over_time_design "${CMAKE_CURRENT_BINARY_DIR}/simulation-thermal-over-time.mitcad")
  add_test(NAME cli.simulation_thermal_over_time
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_thermal_over_time.json"
            --save "${over_time_design}")
  set_tests_properties(cli.simulation_thermal_over_time PROPERTIES FIXTURES_SETUP cli_simulation_over_time)
  add_test(NAME cli.simulate_over_time
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${over_time_design}" "-DSTUDY=Cooling"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/simulate-over-time"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/simulate-over-time-test.cmake")
  set_tests_properties(cli.simulate_over_time PROPERTIES FIXTURES_REQUIRED cli_simulation_over_time)
endif()
