# SPDX-License-Identifier: MIT
# A frame corner's three weighted tangent roundings that meet past a tip
# they consume (mitcad#5042, after mitcad#4894;
# f3d-frame-corner-roundings-test.py), the design found by its content id
# in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Fillet1 parametric and
# verified with its inputs read and the tangency weight 2, its change the
# file's +104.6 mm3, the items after it as before; skipped without the
# design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_frame_corner_roundings
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-frame-corner-roundings-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-frame-corner-roundings")
  set_tests_properties(cli.f3d_frame_corner_roundings PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d frame corner roundings: skipped")
endif()
