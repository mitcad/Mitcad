# SPDX-License-Identifier: MIT
# Parts of the reported assembly of MitCad Cloud report #1634 that were in
# the last list of failing parts without a test (mitcad#6709, the follow-up
# of mitcad#6610), as ipt-reported-6193.cmake has them: each found by its
# content id in cloud-1634/ under MITCAD_MITCAD_REPORTED, the timeline items
# named come in parametric (skipped without the part). One import per part.
#   taper_block_*: three sizes of one part, each with two taper pipe tapped
#     holes (1/4 inch in a and b, 1/8 inch in c), whose bore is the thread's
#     cone down to its depth (mitcad#6193); a straight one took away 3.4 %
#     and 8 % less than the file's.
#   two_tubes: a hole short by the same volume as the 1/8 inch ones of c in
#     each of two tubes; the second tube (item 15) is a revolution stored as
#     a join that touches no body, which the file keeps as a body of its own
#     until a later revolution joins the two.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS
      "taper_block_a;e364d76c;30,33"
      "taper_block_b;12ebcea7;30,33"
      "taper_block_c;7a929d46;30,33"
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
