# SPDX-License-Identifier: MIT
# Propeller studies (mitcad#6074) on the real kernel: a lofted two-bladed
# propeller read off its bodies (chord and twist by radius, the axis from
# its hub, the direction of rotation), its thrust, torque and shaft power
# standing and in flight against values worked out apart, its results out
# of date with the operating point; its load and its rotation on one blade
# held at the root; and what is refused in words.
add_test(NAME cli.simulation_propeller
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_propeller.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/simulation-propeller.mitcad")
# Its design is that of cli.simulation_kept_* too (mitcad#6123).
set_tests_properties(cli.simulation_propeller PROPERTIES FIXTURES_SETUP cli_simulation_propeller)
# One of the measured propellers, modelled in the private test data.
add_test(NAME cli.simulation_propeller_measured
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/propeller-measured-test.cmake")
set_tests_properties(cli.simulation_propeller_measured PROPERTIES
  SKIP_REGULAR_EXPRESSION "propeller measured: skipped")
