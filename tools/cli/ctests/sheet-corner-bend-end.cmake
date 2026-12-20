# SPDX-License-Identifier: MIT
# Corner Round and Corner Chamfer at the end of a bend whose face's side
# runs on along the bend line, beside a Tear's slit (mitcad#5653, GitHub
# report #1781; sheet-corner-bend-end-test.py): the corner is filled in the
# flat outline as a Sheet Cut with a rounded corner leaves it, the body and
# the Flat Pattern (area, tears, DXF) have it, Unfold, Refold and a reopen
# keep it, an ordinary Fillet or Chamfer does the same with its warning,
# and a round larger than the bend's side or a side square to the bend line
# is refused in words.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_corner_bend_end
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-corner-bend-end-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-corner-bend-end")
  set_tests_properties(cli.sheet_corner_bend_end PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
