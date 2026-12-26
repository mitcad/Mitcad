# SPDX-License-Identifier: MIT
# The first load steps of the reported nonlinear study of GitHub
# mitcad/Mitcad#1947 (mitcad#6794), found by its content id in github-1947/
# under MITCAD_MITCAD_REPORTED, on the real kernel
# (simulation-nonlinear-reported-test.py): a lattice pressed along a
# stress-strain curve that hardens little. Each step converges whole, none is
# halved; the study's check notes that the curve's strains look like percent
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_nonlinear_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-nonlinear-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-nonlinear-reported")
  set_tests_properties(cli.simulation_nonlinear_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "simulation nonlinear reported: skipped")
endif()
