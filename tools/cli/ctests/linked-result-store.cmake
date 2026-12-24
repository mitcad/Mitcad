# SPDX-License-Identifier: MIT
# An assembly whose linked part changed after it was saved takes the part's
# results from the result store on opening (mitcad#6131, GitHub
# mitcad/Mitcad#1877; linked-result-store-test.py): the report's part (a
# plate, a hole, its pattern, 20 bosses: 23 features) and steps. With the
# part's results in the store the opening evaluates none of them; with an
# empty store the first opening stores them and the second evaluates none.
# The `Result store:` line counts the linked design's restored and evaluated
# features and its time, and says nothing of it with --keep-links. The same
# two openings for a part linked with its components and for one linked with
# its construction geometry.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.linked_result_store
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/linked-result-store-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/linked-result-store")
  set_tests_properties(cli.linked_result_store PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
