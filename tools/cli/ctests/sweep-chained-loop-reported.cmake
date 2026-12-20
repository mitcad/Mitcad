# SPDX-License-Identifier: MIT
# A Sweep along a 3D sketch's fit-point spline (mitcad#5639) on the
# reporter's design of MitCad Cloud report #2159, found by its content id in
# cloud-2159/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (sweep-chained-loop-reported-test.py): the spline alone gives one valid
# solid; with Chain Selection the lines through its points join it into a
# closed loop that touches itself, and the Sweep and a Pipe along it are
# refused in words naming Chain Selection, not "an invalid shape" (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sweep_chained_loop_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sweep-chained-loop-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sweep-chained-loop-reported")
  set_tests_properties(cli.sweep_chained_loop_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sweep chained loop reported: skipped")
endif()
