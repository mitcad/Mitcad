# SPDX-License-Identifier: MIT
# The static study of MitCad Cloud report #2614 (mitcad#7364), found by its
# content id in cloud-2614/ under MITCAD_MITCAD_REPORTED, on the real kernel
# (simulation-solver-preparation-reported-test.py); the program ended as its
# solver was prepared. Solved as saved, and, twice a day
# (tools/test-categories.tsv), on the fine mesh the reported solve was
# started with, which takes minutes (skipped without the design). A study that
# is not solved is diagnosed, which takes minutes too: hence the timeout.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_solver_preparation_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-solver-preparation-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-solver-preparation-reported")
  set_tests_properties(cli.simulation_solver_preparation_reported PROPERTIES TIMEOUT 1200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "simulation solver preparation reported: skipped")
  add_test(NAME cli.simulation_solver_preparation_first_mesh
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-solver-preparation-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-solver-preparation-first-mesh" --first-mesh)
  set_tests_properties(cli.simulation_solver_preparation_first_mesh PROPERTIES TIMEOUT 3600 PROCESSORS 4
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "simulation solver preparation reported: skipped")
endif()
