# SPDX-License-Identifier: MIT
# A Through All extrude with a second distance (GitHub mitcad/Mitcad#1533,
# mitcad#4407), a format-55 .sc design under MITCAD_MITCAD_REPORTED in
# github-1533/: the cut parametric as two sides, removing 19.249 mm3 and
# its mirrored copy 19.250, as the file's own program measures them
# (solidcraft-through-all-two-sides-reported-test.cmake; skipped without
# the file).
add_test(NAME cli.solidcraft_through_all_two_sides_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-through-all-two-sides-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-through-all-two-sides-reported-test.cmake")
set_tests_properties(cli.solidcraft_through_all_two_sides_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "solidcraft through all two sides reported: skipped" TIMEOUT 600)
