# SPDX-License-Identifier: MIT
# The .f3d designs whose import takes over about 60 s in a bundle check
# (mitcad#6060), each a ctest of its own, f3d.slow_designs.<id>: the rows of
# tools/cli/f3d-designs/ with an `own test:` line, which no part of
# f3d.corpus_designs checks. The same script and the same checks as in a
# part (f3d-designs.cmake with OWN).
#
# Not named f3d.corpus*: the check script runs the corpus group whole,
# without categories, and these are in the twice-daily category
# (tools/test-categories.tsv, a line each; cli.f3d_design_rows checks that
# the rows and the lines name the same designs). REQUIRED_FILES names the
# design's row file, so that a branch that changes it has the design
# checked in its own bundle check, and the scripts f3d-designs.cmake
# includes, for the test's fingerprint. LABELS corpus: the test runner
# plans it as an import, by its design's last run.
if(TARGET mitcad_run_parallel)
  include("${CMAKE_CURRENT_SOURCE_DIR}/f3d-design-rows.cmake")
  f3d_design_rows_read("${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs")
  # As the parts (tools/cli/CMakeLists.txt): a debug build is about three
  # times slower.
  set(f3d_slow_slower 1)
  if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(f3d_slow_slower 3)
  endif()
  foreach(f3d_slow_row IN LISTS f3d_designs)
    string(REGEX REPLACE "\\|.*" "" f3d_slow_id "${f3d_slow_row}")
    list(FIND f3d_own_tests "${f3d_slow_id}" f3d_slow_at)
    if(f3d_slow_at EQUAL -1)
      continue()
    endif()
    f3d_design_own_timeout(f3d_slow_timeout "${f3d_slow_row}")
    add_test(NAME f3d.slow_designs.${f3d_slow_id}
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-designs"
              "-DSLOWER=${f3d_slow_slower}" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
              "-DOWN=${f3d_slow_id}" "-DTIMEOUT=${f3d_slow_timeout}"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs.cmake")
    set_tests_properties(f3d.slow_designs.${f3d_slow_id} PROPERTIES
      SKIP_REGULAR_EXPRESSION "f3d designs: skipped" TIMEOUT ${f3d_slow_timeout} LABELS corpus
      ENVIRONMENT "MITCAD_CORPUS_COUNT=1;MITCAD_CORPUS_KEYS=${f3d_slow_id}"
      REQUIRED_FILES
      "${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs/${f3d_slow_id}.txt;${CMAKE_CURRENT_SOURCE_DIR}/f3d-design-rows.cmake;${CMAKE_CURRENT_SOURCE_DIR}/lab-queue.cmake")
    # These two run alone on a cluster node: judged by their check time, they
    # give a false answer on a node booked twice (W-789). The label corpus
    # stays: the runner plans the import by it and places the test by
    # RUN_SERIAL and the other two.
    if(f3d_slow_id MATCHES "^(0e1db50b|6de035fa)$")
      set_tests_properties(f3d.slow_designs.${f3d_slow_id} PROPERTIES
        RUN_SERIAL TRUE LABELS "corpus;timing;node-only")
    endif()
  endforeach()
endif()
