# SPDX-License-Identifier: MIT
# What the .sldprt corpus tests keep from one run to the next: the hashes
# (mitcad#7417: copies counted from them, a changed file read again) and,
# in the work folder, no files of single parts (mitcad#7568)
# (sldprt-corpus-hashes-test.cmake; no corpus needed).
add_test(NAME cli.sldprt_corpus_hashes
  COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-corpus-hashes"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-hashes-test.cmake")
# (The command names the test's script alone: a check runs the test again
# when the scripts it tests change too.)
set_tests_properties(cli.sldprt_corpus_hashes PROPERTIES TIMEOUT 60
  REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus.cmake;${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-deal.cmake")
