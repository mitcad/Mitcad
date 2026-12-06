# SPDX-License-Identifier: MIT
# Relief corner rounds in the reported design of MitCad Cloud report #1172
# (mitcad#3518, after mitcad#3456 and mitcad#3509), with the real kernel,
# found by its content id under MITCAD_MITCAD_REPORTED in cloud-1172/
# (skipped without it): Fillet2, 3 mm on the 3 mm sheet at the two corners
# at the back of SheetFlange3's 25 x 15 relief, adds exactly its two rounds
# to the folded body, the Flat Pattern and its DXF; Unfold of SheetFlange1's
# bend holding the base and Refold keep them, also after save and reopen
# (sheet-relief-corner-reported-test.cmake).
add_test(NAME cli.sheet_relief_corner_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-relief-corner-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-relief-corner-reported-test.cmake")
set_tests_properties(cli.sheet_relief_corner_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "sheet relief corner reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.sheet_relief_corner_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
