# SPDX-License-Identifier: MIT
# The first load steps of the reported nonlinear study of GitHub
# mitcad/Mitcad#1989 (mitcad#6954), found by its content id in github-1989/
# under MITCAD_MITCAD_REPORTED, on the real kernel
# (simulation-nonlinear-whole-steps-reported-test.py): a lattice pressed past
# yield takes each load step whole, and the second in few
# iterations (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_nonlinear_whole_steps_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-nonlinear-whole-steps-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-nonlinear-whole-steps-reported")
  set_tests_properties(cli.simulation_nonlinear_whole_steps_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "simulation nonlinear whole steps reported: skipped")
endif()
