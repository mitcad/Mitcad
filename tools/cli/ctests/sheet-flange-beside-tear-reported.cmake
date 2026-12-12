# SPDX-License-Identifier: MIT
# A Flange on each free stretch beside a contour flange whose bend relief is
# a Tear, and the edit of a Flange made there before the switch to Tear, on
# the reported design of MitCad Cloud report #1700 (mitcad#4415), in
# cloud-1700/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-flange-beside-tear-reported-test.py): each pick names its stretch
# and a Flange on it builds, the edit keeps its stretch (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_beside_tear_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-beside-tear-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-beside-tear-reported")
  set_tests_properties(cli.sheet_flange_beside_tear_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet flange beside tear reported: skipped")
endif()
