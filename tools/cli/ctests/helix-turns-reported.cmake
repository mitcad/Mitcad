# SPDX-License-Identifier: MIT
# A circle turned along a helix on the reported designs of MitCad Cloud report
# #2714 (mitcad#7825), in cloud-2714/ under MITCAD_MITCAD_REPORTED
# (helix-turns-reported-test.py): turns apart (3, 1, 2.5 and half a turn) are
# valid solids of the asked rise and volume, and overlapping turns keep their
# fillet (skipped without the designs).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.helix_turns_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/helix-turns-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/helix-turns-reported")
  set_tests_properties(cli.helix_turns_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "helix turns reported: skipped")
endif()
