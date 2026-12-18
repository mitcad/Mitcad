# SPDX-License-Identifier: MIT
# Offset Surface of a U sheet by distances that close its bottom (mitcad#5408,
# GitHub #1736), the reporter's script: 0.5 and 0.9 inward and every outward
# distance give three faces with the reported areas, 1, 1.1 and 3 inward fail
# the feature naming the closed face, and no body of untrimmed planes is made
# (tests/offset_surface_closes_face_reported.json).
add_test(NAME cli.offset_surface_closes_face_reported
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/offset_surface_closes_face_reported.json")
set_tests_properties(cli.offset_surface_closes_face_reported PROPERTIES TIMEOUT 300)
