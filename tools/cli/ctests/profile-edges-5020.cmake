# SPDX-License-Identifier: MIT
# Body edges as the profile of Extrude and Revolve (mitcad#5020, GitHub
# #1665) on the geometry kernel: a countersink's top circle extruded into a
# cylinder on the face and revolved into a torus about a picked edge, without
# a sketch; a square of edges with the circle inside as one region with a
# hole; an open chain refused as a solid and made a surface; a chain in no
# one plane a surface along a direction. Saved, then opened again and
# followed through a change of the block (tests/profile_edges_5020.json and
# tests/profile_edges_5020_reopened.json).
set(profile_edges_5020 "${CMAKE_CURRENT_BINARY_DIR}/profile-edges-5020.mitcad")
add_test(NAME cli.profile_edges_5020
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/profile_edges_5020.json"
          --save "${profile_edges_5020}")
set_tests_properties(cli.profile_edges_5020 PROPERTIES TIMEOUT 300
  FIXTURES_SETUP cli_profile_edges_5020)
add_test(NAME cli.profile_edges_5020_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/profile_edges_5020_reopened.json"
          --open "${profile_edges_5020}")
set_tests_properties(cli.profile_edges_5020_reopened PROPERTIES TIMEOUT 300
  FIXTURES_REQUIRED cli_profile_edges_5020)
