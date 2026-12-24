# SPDX-License-Identifier: MIT
# Parts of the reported assembly of MitCad Cloud report #1634 whose replay
# deviated in the whole assembly's import (mitcad#6011), each found by its
# content id in cloud-1634/ under MITCAD_MITCAD_REPORTED and imported alone
# with its design history and the app's hang limit
# (ipt-reported-items-test.py): the timeline items named come in parametric
# (skipped without the part).
#   cli.ipt_first_join_reported: a turned part whose first feature, a
#     revolution, the file stores as a join (timeline item 1).
#   cli.ipt_circular_step_reported: a turned part with the same first
#     revolution and three circular patterns whose angle is the step
#     between copies (timeline items 1, 4, 11 and 14).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS "first_join;5747b21c;1" "circular_step;7f0cc867;1,4,11,14")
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
