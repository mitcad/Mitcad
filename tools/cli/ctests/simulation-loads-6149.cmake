# SPDX-License-Identifier: MIT
# A study's load cases with factors, a force into a face that a parameter
# slants, a rotation, the mesh made and shown before the solve, and each
# case's reactions beside its loads (mitcad#6149).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_loads_6149
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_loads_6149.json")
endif()
