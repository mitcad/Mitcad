# SPDX-License-Identifier: MIT
# A Flange on each free stretch beside a partial contour flange on the
# reported design of MitCad Cloud report #1363 (mitcad#3748, after
# mitcad#3726), in cloud-1363/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (sheet-flange-beside-contour-reported-test.py): both build, the
# Flat Pattern is valid with their bends, each no longer than its stretch,
# and save and reopen keep them on their stretches (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_beside_contour_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-beside-contour-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-beside-contour-reported")
  set_tests_properties(cli.sheet_flange_beside_contour_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet flange beside contour reported: skipped")
endif()
