# SPDX-License-Identifier: MIT
# GitHub #1836's dense nested drawing raised on a plate (mitcad#5889;
# github-1836/ under MITCAD_MITCAD_REPORTED, skipped without it): what a
# user does with it, the drawing inserted in inches with exactly its curves,
# points, profiles and outline set, a plate under it, and the outline set
# raised once on the plate's top face by Extrude Join
# (dense-dxf-timing-test.py --raises-1836), each stage's time and the
# raise's kernel phases (MITCAD_BOOLEAN_TRACE) printed. TIMEOUT 100 s, the
# most a ctest may take; the script's own deadline is a little under it, so
# that a slow run fails with its stages printed and "the raise is too slow:
# optimise the program, see mitcad#5889". A timeout is the signal this test
# is for: it leads to a ticket that makes the program faster, never to a
# relaxed limit or a simplified drawing. Run twice a day
# (tools/test-categories.tsv); timed alone, on a node (the raised body is
# some 28 600 faces). The Emboss raise and the raises' edits run by hand
# (--raises-1836-all).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.dense_dxf_raise_timing_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/dense-dxf-timing-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/dense-dxf-raise-timing"
            --raises-1836)
  set_tests_properties(cli.dense_dxf_raise_timing_reported PROPERTIES TIMEOUT 100 RUN_SERIAL TRUE
    LABELS "timing;node-only" ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "dense dxf raise timing: skipped")
  if(WIN32)
    set_property(TEST cli.dense_dxf_raise_timing_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
