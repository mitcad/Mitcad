# SPDX-License-Identifier: MIT
# Corner Round and Corner Chamfer on the reporter's own corner at a bend's
# end (mitcad#5734, the follow-up of mitcad#5653, GitHub report #1781), the
# design found by its content id in github-1781/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (sheet-corner-bend-end-reported-test.py): a 1 mm round and bevel and an
# ordinary Fillet and Chamfer fill the corner beside the Tear's slit, a
# round of the design's own Sheet Cut radius matches that Sheet Cut's corner
# (volume, Flat Pattern area, the arc against the bend lines), Unfold,
# Refold and a reopen keep the round, a round larger than the bend's side
# is refused in words (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_corner_bend_end_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-corner-bend-end-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-corner-bend-end-reported")
  set_tests_properties(cli.sheet_corner_bend_end_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet corner bend end reported: skipped")
endif()
