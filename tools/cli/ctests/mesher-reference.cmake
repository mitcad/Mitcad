# SPDX-License-Identifier: MIT
# The analysis mesher against the stored reference meshes (mitcad#1335
# section 16, criterion 2; mitcad#3881): the bodies named in
# tools/mesher-reference/check-cases.txt, of the private test files'
# reference folder (MITCAD_MESHER_REFERENCE, written by
# tools/mesher-reference/netgen-reference.py), meshed at the reference's size
# and held to its statistics (faces, worst element, quality distribution,
# volume); skipped without the folder. The chosen bodies keep the test well
# inside a check (mitcad#4811: the whole set of 52 took over an hour); each
# has 90 s. Four are meshed at the same time (mitcad#6542): one after another
# the 12 took 158 to 213 s, the longest of them 53 to 77 s. PROCESSORS books
# the cores for them.
# Each body's estimate is held to its line in estimates.txt (mitcad#7232).
# The bodies of known-worse.txt are listed but do not fail it (mitcad#5558,
# mitcad#5585). The whole set is tools/mesher-reference/compare-all.sh (or
# compare-all.ps1), on request. The Windows VM round sets
# MITCAD_MESHER_REFERENCE to the reference folder there, so that the test
# runs instead of being skipped (mitcad#5962).
add_test(NAME cli.mesher_reference
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mesher-reference"
          "-DCASES=${CMAKE_CURRENT_SOURCE_DIR}/../mesher-reference/check-cases.txt"
          "-DKNOWN=${CMAKE_CURRENT_SOURCE_DIR}/../mesher-reference/known-worse.txt"
          "-DESTIMATES=${CMAKE_CURRENT_SOURCE_DIR}/../mesher-reference/estimates.txt"
          -DBODY_TIMEOUT=90 -DJOBS=4
          -P "${CMAKE_CURRENT_SOURCE_DIR}/mesher-reference-test.cmake")
set_tests_properties(cli.mesher_reference PROPERTIES
  SKIP_REGULAR_EXPRESSION "mesher reference: skipped" TIMEOUT 900 PROCESSORS 4)
