# SPDX-License-Identifier: MIT
# The annotations of STEP AP242 files (mitcad#7236; step-annotations-test.py):
# a design's out, in, out and in again the same, the options of `export` and
# `import`, the hidden ones, AP214, a value changed in the file, and a file
# without annotations equal to that of a design without any.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.step_annotations
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/step-annotations-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/step-annotations")
  set_tests_properties(cli.step_annotations PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
