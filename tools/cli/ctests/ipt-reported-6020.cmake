# SPDX-License-Identifier: MIT
# Parts of the reported assembly of MitCad Cloud report #1634 whose replay
# deviated in the whole assembly's import (mitcad#6020, the follow-up of
# mitcad#6011), each found by its content id in cloud-1634/ under
# MITCAD_MITCAD_REPORTED and imported alone with its design history and the
# app's hang limit (ipt-reported-items-test.py): the timeline items named
# come in parametric (skipped without the part). A failing run prints the
# `.ipt` decoder's slots of the part's holes and rectangular patterns.
#   cli.ipt_pattern_sense_reported: a part whose rectangular pattern of 15
#     copies along Y (timeline item 21) lies on both sides of the original,
#     its symmetric setting read from the pattern (mitcad#6193).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS "pattern_sense;4742eaeb;21")
    list(GET case 0 label)
    list(GET case 1 part)
    list(GET case 2 items)
    add_test(NAME cli.ipt_${label}_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/ipt-reported-items-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/ipt-reported-items-${label}"
              --part ${part} --items ${items} --label ${label})
    set_tests_properties(cli.ipt_${label}_reported PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "ipt reported items ${label}: skipped")
  endforeach()
endif()
