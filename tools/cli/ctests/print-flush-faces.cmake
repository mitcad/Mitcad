# SPDX-License-Identifier: MIT
# Print Appearance's Exclude on a face of the body that a feature's own face
# lies flush with, on the real kernel (mitcad#6871; print-flush-faces-test.py):
# a plate's top that a modelled thread ends in, a box's walls that a lip goes
# on from and a plate with a gear as thick in its end.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.print_flush_faces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/print-flush-faces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/print-flush-faces")
  set_tests_properties(cli.print_flush_faces PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
