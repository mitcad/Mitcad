# SPDX-License-Identifier: MIT
# One Flange on four edges that do not meet, on the reported design of
# MitCad Cloud report #1531 (mitcad#4051), found by its content id in
# cloud-1531/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-flange-edges-apart-reported-test.py): the edges along the four
# walls on the joined caps of a flat sheet of five panels are the walls'
# straight boundaries; one Flange on the four edges builds with the volume
# of the four single flanges within 0.000001 mm3, and the sheet unfolds
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_edges_apart_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-edges-apart-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-edges-apart-reported")
  set_tests_properties(cli.sheet_flange_edges_apart_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet flange edges apart reported: skipped")
endif()
