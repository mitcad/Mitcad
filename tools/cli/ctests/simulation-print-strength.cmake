# SPDX-License-Identifier: MIT
# Print Strength studies (mitcad#5986): a bar with its own print settings on
# the real kernel, the study's values read from them with their sources, the
# study's own marked, the check naming a material's missing values across
# the layers, and a solve whose two safety factors and mass are checked by
# hand (tests/simulation_print_strength.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_print_strength
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_print_strength.json")
endif()
