# SPDX-License-Identifier: MIT
# What a study's stresses are measured against, in bars of even stress on the
# real kernel (tests/simulation_safety_factors.json): each body's own
# strength beside beams, bodies without a yield strength, plastic bodies
# and hot ones.
add_test(NAME cli.simulation_safety_factors
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_safety_factors.json")
