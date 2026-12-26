# SPDX-License-Identifier: MIT
# The reported plate with a countersunk hole (mitcad#6764, GitHub
# mitcad/Mitcad#1945) made and solved from the command line on coarse and
# fine meshes (simulation-flat-corner-reported-test.py): the coarse meshes'
# largest stress and safety factor within 20 % of the fine one's, where one
# curved element nearly folded flat at its corner made the stress 80 times
# too high.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_flat_corner_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-flat-corner-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-flat-corner-reported")
  set_tests_properties(cli.simulation_flat_corner_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
