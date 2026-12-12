# SPDX-License-Identifier: MIT
# A reported sheet-metal case (GitHub mitcad/Mitcad#1473, mitcad#4241;
# f3d-reported-metal-case-test.py): its rule's K-factor, stored right after
# the corner relief size, is read, so every sheet rule has the file's 0.44
# and no face fails on its rule; the faces that still fall back for their
# profiles are not checked (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_metal_case
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-metal-case-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-metal-case")
  set_tests_properties(cli.f3d_reported_metal_case PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported metal case: skipped")
endif()
