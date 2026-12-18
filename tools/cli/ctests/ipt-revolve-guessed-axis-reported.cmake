# SPDX-License-Identifier: MIT
# The part of the reported assembly of MitCad Cloud report #1634 whose
# replay stopped making progress on a guessed revolve axis (mitcad#5352),
# found by its content id in cloud-1634/ under MITCAD_MITCAD_REPORTED and
# imported alone with its design history and the app's hang limit
# (ipt-revolve-guessed-axis-reported-test.py): the replay ends with its
# timeline, no item hangs in the geometry kernel, and the item's
# definitions are printed (skipped without the part).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.ipt_revolve_guessed_axis_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/ipt-revolve-guessed-axis-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/ipt-revolve-guessed-axis-reported")
  set_tests_properties(cli.ipt_revolve_guessed_axis_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "ipt revolve guessed axis reported: skipped")
endif()
