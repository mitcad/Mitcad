# SPDX-License-Identifier: MIT
# Aerodynamics studies (mitcad#6073): a glider of 1.6 m modelled on the real
# kernel, its wing's one half mirrored; the aircraft read off its bodies
# before any solve, the stall speed, level flight, balance and stability
# against a calculation written apart from MitCad, the fields along the
# wing, the masses typed and added, and the refusals in words
# (tests/simulation_aerodynamics.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_aerodynamics
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_aerodynamics.json"
            --save "${CMAKE_CURRENT_BINARY_DIR}/simulation-aerodynamics.mitcad")
  # Its design is that of cli.simulation_kept_* too (mitcad#6123).
  set_tests_properties(cli.simulation_aerodynamics PROPERTIES FIXTURES_SETUP cli_simulation_aerodynamics)
endif()
