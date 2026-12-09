# SPDX-License-Identifier: MIT
# A reported chain link (mitcad#3766; f3d-reported-start-face-joins-test.py):
# its joins that start on a face, the extrusion up to another face, the
# sketch with an offset of a projected line, the extrusion of an older
# profile, the join of three bodies, the rounding along a knife edge
# (mitcad#3887) and the join with the mirror image (mitcad#3897), which
# consumes the image (mitcad#3925), come in parametric, no item is partial or
# falls back, no stored-bodies step ends the import, and the five named size
# parameters raised by 20 % rebuild without a failed feature, one body, four
# of them changing its volume (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_start_face_joins
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-start-face-joins-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-start-face-joins")
  set_tests_properties(cli.f3d_reported_start_face_joins PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported start face joins: skipped")
endif()
