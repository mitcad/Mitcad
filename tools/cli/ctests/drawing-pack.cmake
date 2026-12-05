# SPDX-License-Identifier: MIT
# Export Drawing Pack through OCCT (mitcad#3493, drawing-pack-test.py):
# mitcad-cli pack over a project of three designs made by
# tests/drawing_pack_*.json, the plate read at its recorded version: taken
# names listed and nothing written until a choice is given; then STEP,
# drawing PDF, face DXF, 3MF and Flat Pattern DXF files written under the
# prefix and the stamp, a missing face failing partway through without
# stopping the rest, the drawings that are not there named; the files equal
# to the single exports' (compare-step, export, export-drawing, export-flat); a
# second run over them writes nothing over; the designs and their versions
# unchanged.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_pack
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-pack-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-pack")
  set_tests_properties(cli.drawing_pack PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
