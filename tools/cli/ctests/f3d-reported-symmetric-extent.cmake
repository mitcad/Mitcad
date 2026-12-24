# SPDX-License-Identifier: MIT
# A reported design (GitHub #1886, mitcad#6249;
# f3d-reported-symmetric-extent-test.py): a symmetric Rectangular Pattern by
# extent places its holes and their mirror where the file does, and the
# rounding over the row of countersinks is parametric and the file's (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_symmetric_extent
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-symmetric-extent-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-symmetric-extent")
  set_tests_properties(cli.f3d_reported_symmetric_extent PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported symmetric extent: skipped")
endif()
