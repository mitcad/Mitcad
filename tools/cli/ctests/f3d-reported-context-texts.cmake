# SPDX-License-Identifier: MIT
# A reported vise of three components (mitcad#3358;
# f3d-reported-context-texts-test.py): no item falls back and the stored
# bodies do not replace the replay (the stored screw read as a solid, the
# texts drawn in the design's context on the moved jaw and screw on their
# faces), the screw's text sketches and the jaw's groove with every linked
# curve a projection, and the jaw's height and clearance changes rebuilding
# without a failed feature (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_context_texts
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-context-texts-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-context-texts")
  set_tests_properties(cli.f3d_reported_context_texts PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported context texts: skipped")
endif()
