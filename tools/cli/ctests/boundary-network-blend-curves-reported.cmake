# SPDX-License-Identifier: MIT
# Boundary Surface's Network through the two Blend Curves of GitHub
# mitcad/Mitcad#1346's design (mitcad#3909), the archive under
# MITCAD_MITCAD_REPORTED in github-1346/: the edge of each body one way, the
# blends crossing them, one face previewed and committed, made again when
# the blends change, the entries kept on save and reopen
# (boundary-network-blend-curves-reported-test.cmake; skipped without the
# design).
add_test(NAME cli.boundary_network_blend_curves_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/boundary-network-blend-curves-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/boundary-network-blend-curves-reported-test.cmake")
set_tests_properties(cli.boundary_network_blend_curves_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "boundary network blend curves reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.boundary_network_blend_curves_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
