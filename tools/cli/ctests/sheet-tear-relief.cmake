# SPDX-License-Identifier: MIT
# A Tear bend relief (mitcad#4052, the type slit: no material removed),
# with the real kernel: a Fold line, a Flange and Face's Bend Edges ending
# inside material, each with a slit of the 0.00001 mm clearance beside its
# ends; the analytic volumes and Flat Pattern areas less only that
# clearance's material, two tears of the expected length each as one cut
# line, Unfold and Refold, and Rectangular and Round reliefs of size 0
# refused in words (tests/sheet_tear_relief_*.json).
add_test(NAME cli.sheet_tear_relief_fold
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_tear_relief_fold.json")
set_tests_properties(cli.sheet_tear_relief_fold PROPERTIES TIMEOUT 180)
add_test(NAME cli.sheet_tear_relief_flange
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_tear_relief_flange.json")
set_tests_properties(cli.sheet_tear_relief_flange PROPERTIES TIMEOUT 180)
add_test(NAME cli.sheet_tear_relief_bend_edges
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_tear_relief_bend_edges.json")
set_tests_properties(cli.sheet_tear_relief_bend_edges PROPERTIES TIMEOUT 180)
# A Tear on the reported design of MitCad Cloud report #1507, found by its
# content id in cloud-1507/ under MITCAD_MITCAD_REPORTED (skipped without
# it; sheet-tear-relief-reported-test.py): SheetContourFlange1 (two lines
# on the sheet's edge, offsets 35 and 50) with a Tear at both ends builds;
# its volume is the Round relief's plus the analytic difference; two tears;
# Unfold, Refold, save and reopen; Rectangular and Round of 0 refused; the
# preview's sizes are the offsets and the relief only.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_tear_relief_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-tear-relief-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-tear-relief-reported")
  set_tests_properties(cli.sheet_tear_relief_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet tear relief reported: skipped")
endif()
