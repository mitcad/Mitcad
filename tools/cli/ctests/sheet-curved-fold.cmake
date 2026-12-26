# SPDX-License-Identifier: MIT
# A board sheet folded along a curved line with the real kernel
# (mitcad#6787; sheet-curved-fold-test.py): the folded sheet's planes and
# cones, its volume the blank's area times the thickness, the crease on its
# circle, holes across it drawn in the blank and cut between Unfold and
# Refold, an edited angle and thickness, undo, save and reopen, a lamp shade
# of an open strip of 254 degrees (255 refused), metal refused, and the
# crease as one arc in the die line, a cut sheet and a drawing.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_curved_fold
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-curved-fold-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-curved-fold")
  set_tests_properties(cli.sheet_curved_fold PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
