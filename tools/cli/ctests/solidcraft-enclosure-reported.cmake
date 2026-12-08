# SPDX-License-Identifier: MIT
# GitHub #926's enclosure (mitcad#3220), a format-74 .sc design in the
# reporter's archive under MITCAD_MITCAD_REPORTED in github-926/: the
# enclosure and its lid valid with the file's cutouts, vent patterns and
# engraving (volumes within 0.1 % of the file's own result), no feature
# failed or unmapped, every timeline feature computing
# (solidcraft-enclosure-reported-test.cmake; skipped without the file).
add_test(NAME cli.solidcraft_enclosure_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-enclosure-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-enclosure-reported-test.cmake")
set_tests_properties(cli.solidcraft_enclosure_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "solidcraft enclosure reported: skipped" TIMEOUT 600)
