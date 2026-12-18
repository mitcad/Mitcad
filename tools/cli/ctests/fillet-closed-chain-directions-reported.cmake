# SPDX-License-Identifier: MIT
# GitHub #1716's design (mitcad#5275), the archive under
# MITCAD_MITCAD_REPORTED in github-1716/: two tapered blocks with rounded
# corners whose top rims are rounded (closed chains whose contact line folds
# at each corner), differing only in the directions of two sketch lines,
# build without an error and the same body, extruded 10 and rounded with 1
# and extruded 5 and rounded with 2 (fillet-closed-chain-directions-reported-test.cmake;
# skipped without the design; the synthetic case with all 16 directions is
# geometry.port.5275).
add_test(NAME cli.fillet_closed_chain_directions_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-closed-chain-directions-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-closed-chain-directions-reported-test.cmake")
set_tests_properties(cli.fillet_closed_chain_directions_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet closed chain directions reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.fillet_closed_chain_directions_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
