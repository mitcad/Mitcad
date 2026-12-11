# SPDX-License-Identifier: MIT
# Convert to Sheet Metal across formed bends of bodies with hardware fused
# into them (mitcad#4189, follow-up of mitcad#4088, cloud report 1473):
# - a nut whose shank fills its mounting hole only in part: the sheet keeps
#   the mounting hole, larger than the bore; with the shank flush the body
#   holds no trace of it, and a warning says the sheet keeps the bore;
# - the reporter's example panel made by MitCad itself (a tray with closed
#   corners, a hem, nine nuts, six embossed bosses, four countersunk holes),
#   exported to STEP, imported, converted on its base's outer face with no
#   Bend Edges, its Flat Pattern valid and exported as a DXF with the holes
#   (sheet-convert-formed-example-panel-test.py).
add_test(NAME cli.sheet_convert_formed_nut_mounting_hole
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_nut_mounting_hole.json")
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_convert_formed_example_panel
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-convert-formed-example-panel-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-convert-formed-example-panel")
  set_tests_properties(cli.sheet_convert_formed_example_panel PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
