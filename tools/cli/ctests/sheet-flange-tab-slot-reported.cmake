# SPDX-License-Identifier: MIT
# A lip with slots for the tabs of another wall, on the reported design of
# MitCad Cloud report #1940 (mitcad#5004), found by its content id in
# cloud-1940/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-flange-tab-slot-reported-test.py): as saved the lip is refused
# naming the end walls and saying to cut the slot first or draw it in its
# profile; with the two slots drawn as holes in its profile it builds with
# the end walls' tabs through them, the sheet valid and its Flat Pattern
# developed (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_tab_slot_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-tab-slot-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-tab-slot-reported")
  set_tests_properties(cli.sheet_flange_tab_slot_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet flange tab slot reported: skipped")
endif()
