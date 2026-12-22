# SPDX-License-Identifier: MIT
# The reported assembly of MitCad Cloud report #1634 (mitcad#5375), found by
# its content id in cloud-1634/ under MITCAD_MITCAD_REPORTED and imported
# whole with every part's design history and the app's hang limit
# (iam-history-reported-test.py): the import ends, every part file comes
# in, replayed or as its stored bodies with its reason, and each part's
# result is printed by its content id with the list of the failing parts
# (skipped without the assembly). Labelled node-only: 554 parts replayed
# in one process take long and much memory.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.iam_history_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/iam-history-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/iam-history-reported")
  set_tests_properties(cli.iam_history_reported PROPERTIES TIMEOUT 7200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "iam history reported: skipped"
    LABELS node-only)
endif()
