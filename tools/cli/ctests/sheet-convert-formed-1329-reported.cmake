# SPDX-License-Identifier: MIT
# The four reported .ipt sheet-metal parts of GitHub mitcad/Mitcad#1329
# (mitcad#3830; sheet-convert-formed-1329-reported-test.py), found by their
# content ids in github-1329/ under MITCAD_MITCAD_REPORTED, imported as the
# report opens them and converted with their own sheet rules from each side
# of their largest face: the cover (walls running past the base at the
# corners, edges folded back 180 degrees) and the hood convert into one
# sheet with the measured blank; the door (a blind hole in a bend, cut
# through it square to the material) and the bracket (ends cut 2.1 degrees
# off square, cut square along the picked side's edges) convert too, each
# with its warning and blank (mitcad#3886; skipped without the archive).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_convert_formed_1329_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-convert-formed-1329-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-convert-formed-1329-reported")
  set_tests_properties(cli.sheet_convert_formed_1329_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet convert formed 1329 reported: skipped")
endif()
