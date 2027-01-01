# SPDX-License-Identifier: MIT
# Ends of several tubes trimmed to one face with the real kernel (mitcad#8196;
# build-trim-test.py): square and round tubes to a plane oblique to all of
# them, flush and with a gap, and to a beam placed after them, also after its
# section changes and in the saved design. All geometry synthetic.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.build_trim
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-trim-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-trim")
  set_tests_properties(cli.build_trim PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
