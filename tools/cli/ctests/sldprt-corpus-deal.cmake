# SPDX-License-Identifier: MIT
# How the .sldprt corpus is dealt to its tests (mitcad#6059), on planted
# parts and a stand-in for mitcad-cli: every content is imported by exactly
# one of the shares, the parts of 30 s or more by the slow ones alone,
# a copy is counted and not imported (sldprt-corpus-deal-test.cmake); and
# the times the tests are dealt by, with the slow tests' lines in
# tools/test-categories.tsv. The stand-in is a shell script: not on
# Windows.
if(NOT WIN32)
  add_test(NAME cli.sldprt_corpus_deal
    COMMAND "${CMAKE_COMMAND}" "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus.cmake"
            "-DTIMES=${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-times.txt"
            "-DCATEGORIES=${CMAKE_SOURCE_DIR}/tools/test-categories.tsv"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-corpus-deal"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-deal-test.cmake")
  set_tests_properties(cli.sldprt_corpus_deal PROPERTIES
    PASS_REGULAR_EXPRESSION "sldprt corpus deal: ok")
endif()
