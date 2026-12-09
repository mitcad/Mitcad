# SPDX-License-Identifier: MIT
# A reported knob with a dial (mitcad#3768;
# f3d-reported-linked-sketch-curves-test.py): no item falls back or is
# partial, the ring sketch's linked curves are projections of the first
# sketch's shaft outline and its circular pattern imports with its
# suppressed instances skipped, and each named size parameter raised by 20 %
# changes the bodies without a failed feature (the larger shaft's drafts
# rebuild, mitcad#3843, and its rounding along the shaft's flat, mitcad#3863)
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_linked_sketch_curves
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-linked-sketch-curves-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-linked-sketch-curves")
  set_tests_properties(cli.f3d_reported_linked_sketch_curves PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported linked sketch curves: skipped")
endif()
