# SPDX-License-Identifier: MIT
# The .sldprt corpus test's lines per part (mitcad#5581): on two planted
# parts and a stand-in for mitcad-cli, sldprt-corpus.cmake prints each
# part's parametric sketches of those read and each sketch of a replayed
# history that did not come in parametric, with the replay's notes of it
# (sldprt-corpus-sketch-lines-test.cmake). The stand-in is a shell script:
# not on Windows.
if(NOT WIN32)
  add_test(NAME cli.sldprt_corpus_sketch_lines
    COMMAND "${CMAKE_COMMAND}" "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus.cmake"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-corpus-sketch-lines"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-sketch-lines-test.cmake")
  set_tests_properties(cli.sldprt_corpus_sketch_lines PROPERTIES
    PASS_REGULAR_EXPRESSION "sldprt corpus sketch lines: ok")
endif()
