# SPDX-License-Identifier: MIT
# Rubber in a nonlinear study (mitcad#6434): an O-ring held by nothing but its
# groove and its lid, meshed and solved on the real kernel, squeezed by 25 %;
# its force and its contact pressure against a calculation written apart from
# MitCad, and what small displacements and a linear study say of rubber
# (tests/simulation_rubber_seal.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_rubber_seal
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_rubber_seal.json")
  set_tests_properties(cli.simulation_rubber_seal PROPERTIES TIMEOUT 100)
endif()
