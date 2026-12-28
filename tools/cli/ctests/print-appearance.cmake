# SPDX-License-Identifier: MIT
# Print Appearance (mitcad#6169; print-appearance-test.py): a plate with a
# hole, its mirrored and its patterned copies, a circle's cut, threads, a
# gear, a rounded pocket, a snap fit and an emboss, its appearance's height
# image as relief in the STL and 3MF files; what each Exclude box leaves
# smooth, the smooth faces to the last bit, and files without the option as
# they were. On a second plate a cosmetic Thread feature patterned alone over
# plain holes (mitcad#6744).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.print_appearance
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/print-appearance-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/print-appearance")
  set_tests_properties(cli.print_appearance PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
