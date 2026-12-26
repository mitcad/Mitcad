# SPDX-License-Identifier: MIT
# Keep as Placement from the agent clients (mitcad#6688;
# fold-occurrence-move-test.py): fold_occurrence_move through mitcad-cli run
# and mitcad-cli mcp on two parts, one turned 180 degrees about Z by Move1.
# Both give the same answer, no Move in the timeline, the turned placement as
# the part's own, one undo step, a saved design that opens so, and the same
# refusal for a grounded part.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fold_occurrence_move
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fold-occurrence-move-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fold-occurrence-move")
  set_tests_properties(cli.fold_occurrence_move PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
