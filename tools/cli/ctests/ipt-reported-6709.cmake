# SPDX-License-Identifier: MIT
# A part of the reported assembly of MitCad Cloud report #1634 that was in
# the last list of failing parts without a test (mitcad#6709, the follow-up
# of mitcad#6610), as ipt-reported-6193.cmake has them: found by its content
# id in cloud-1634/ under MITCAD_MITCAD_REPORTED, the timeline items named
# come in parametric (skipped without the part).
#   two_tubes: a 1/8 inch taper pipe tapped hole in each of two tubes, whose
#     bore is the thread's cone down to its depth (mitcad#6193), a straight
#     one taking away 8 % less than the file's; the second tube (item 15) is
#     a revolution stored as a join that touches no body, which the file
#     keeps as a body of its own until a later revolution joins the two.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS
      "two_tubes;032f9ce1;11,15,21")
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
