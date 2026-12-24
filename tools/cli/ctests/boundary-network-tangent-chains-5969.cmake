# SPDX-License-Identifier: MIT
# Boundary Surface through chains of tangent curves (mitcad#5969, GitHub
# mitcad/Mitcad#1847) with the real kernel
# (tests/boundary_network_tangent_chains_5969.json): a network whose curves
# one way are a line, an arc and a line each offsets by 0.01 and 2 mm and
# thickens by 2 mm (and that solid shells), a one-way Boundary Surface
# through the same chains offsets, and the reporter's controls (a Loft with Tangent Edges Merge, a
# network of the arcs alone) are as before.
add_test(NAME cli.boundary_network_tangent_chains_5969
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/boundary_network_tangent_chains_5969.json")

# The same on the reporter's design (its archive in github-1847/ under
# MITCAD_MITCAD_REPORTED; skipped without it): OffsetSurface1 and Thicken1
# build on BoundarySurface1, the controls as before.
add_test(NAME cli.boundary_network_tangent_chains_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/boundary-network-tangent-chains-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/boundary-network-tangent-chains-reported-test.cmake")
set_tests_properties(cli.boundary_network_tangent_chains_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "boundary network tangent chains reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.boundary_network_tangent_chains_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
