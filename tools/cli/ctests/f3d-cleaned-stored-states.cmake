# SPDX-License-Identifier: MIT
# A cut and a rounding on the file's stored states cleaned of faces
# narrower than the import tolerance (mitcad#5050, after mitcad#4822;
# f3d-cleaned-stored-states-test.py), the design found by its content id
# in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Revolve2 keeping the stored
# bodies, Extrude7 falling back on its state 13 cleaned of 2 narrow faces
# (unsolved: bands wider than the tolerance at a point stay, mitcad#5157),
# Fillet4 parametric and verified (its loops round a spline tube's cut,
# port patch 5263, mitcad#5263), the other items as before, the
# cleaning's trace lines printed; skipped without the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_cleaned_stored_states
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-cleaned-stored-states-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-cleaned-stored-states")
  set_tests_properties(cli.f3d_cleaned_stored_states PROPERTIES TIMEOUT 1200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d cleaned stored states: skipped")
endif()
