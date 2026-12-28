# SPDX-License-Identifier: MIT
# The estimate of a study's elements near its finished mesh, on the real
# kernel (tests/simulation_mesh_estimate.json, mitcad#7085): a box whose
# largest element size alone makes its mesh.
add_test(NAME cli.simulation_mesh_estimate
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_mesh_estimate.json")
set_tests_properties(cli.simulation_mesh_estimate PROPERTIES TIMEOUT 100)
