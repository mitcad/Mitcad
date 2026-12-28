# SPDX-License-Identifier: MIT
# A modal study whose factor and solves are shared among the cores
# (mitcad#7084; tests/simulation_modal_large.json, on the real kernel): its
# natural frequency against beam theory, and how long its factorisations and
# its solves took, printed from its own stage times
# (simulation-modal-large-test.cmake).
add_test(NAME cli.simulation_modal_large
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/simulation-modal-large"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/simulation-modal-large-test.cmake")
set_tests_properties(cli.simulation_modal_large PROPERTIES TIMEOUT 100)
