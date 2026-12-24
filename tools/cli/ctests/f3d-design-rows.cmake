# SPDX-License-Identifier: MIT
# The row files of f3d.corpus_designs, one per design in f3d-designs/
# (mitcad#4252; f3d-design-rows-test.cmake): every row file reads, and a
# broken one fails only its own design, named by its file, while the
# designs beside it are still checked. Needs no corpus.
add_test(NAME cli.f3d_design_rows
  COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-design-rows"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-design-rows-test.cmake")
# (It reads the test categories too: the designs with a test of their own
# have a line each there, mitcad#6060.)
set_tests_properties(cli.f3d_design_rows PROPERTIES TIMEOUT 120
  REQUIRED_FILES "${CMAKE_SOURCE_DIR}/tools/test-categories.tsv;${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs")
