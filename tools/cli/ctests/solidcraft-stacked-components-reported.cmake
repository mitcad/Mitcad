# SPDX-License-Identifier: MIT
# GitHub #1686's design (mitcad#5088), a format-91 .sc design in the
# reporter's archive under MITCAD_MITCAD_REPORTED in github-1686/: four
# components whose planes, sketches and extrudes stand on each other's
# faces; the four bodies valid, none of the 35 features failed or unmapped,
# the picks on other components' faces linked (also where a face of the
# own component lies at the same place), every timeline feature computing
# (solidcraft-stacked-components-reported-test.cmake; skipped without the
# file).
add_test(NAME cli.solidcraft_stacked_components_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-stacked-components-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-stacked-components-reported-test.cmake")
set_tests_properties(cli.solidcraft_stacked_components_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "solidcraft stacked components reported: skipped" TIMEOUT 600)
